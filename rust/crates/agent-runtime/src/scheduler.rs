//! 工具按声明调度。只有连续的只读、幂等、可并行调用可以重叠。
use crate::{RuntimeError, SessionListener, ToolRegistry, truncate_tokens};
use agent_core::{
    CancelToken, Json, RuntimeContract, ToolContext, ToolError, ToolHandler, permissions_allow,
    validate_instance,
};
use agent_protocol::ToolCall;
use futures_util::{StreamExt, TryStreamExt, stream};
use std::collections::HashSet;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::Semaphore;

pub(crate) struct ToolOutcome {
    pub body: String,
    pub truncated: bool,
    pub is_error: bool,
}

impl ToolOutcome {
    fn error(error: ToolError, limit: usize) -> Self {
        let (message, truncated) = truncate_tokens(&error.to_string(), limit);
        let body = Json::obj([
            ("ok", Json::Bool(false)),
            ("error_code", Json::str(error.code())),
            ("error", Json::str(message)),
        ])
        .canonical_string();
        Self {
            body,
            truncated,
            is_error: true,
        }
    }
}

struct Job {
    handler: Arc<dyn ToolHandler>,
    arguments: Json,
    parallel: bool,
}

pub(crate) struct ToolScheduler<'a> {
    contract: &'a RuntimeContract,
    registry: &'a ToolRegistry,
    timeout: Duration,
    permits: Arc<Semaphore>,
    // 仅限当前用户轮次，不从历史自动重放工具。
    submitted: HashSet<(String, String)>,
}

impl<'a> ToolScheduler<'a> {
    pub fn new(
        contract: &'a RuntimeContract,
        registry: &'a ToolRegistry,
        timeout_ms: Option<u64>,
    ) -> Self {
        let policy = &contract.loop_decl;
        Self {
            contract,
            registry,
            timeout: Duration::from_millis(timeout_ms.unwrap_or(policy.tool_timeout_ms.into())),
            permits: Arc::new(Semaphore::new(policy.max_parallel_tools as usize)),
            submitted: HashSet::new(),
        }
    }

    fn prepare(
        &mut self,
        offered: &[agent_core::ToolSpec],
        call: &ToolCall,
        listener: &dyn SessionListener,
    ) -> Result<Job, ToolError> {
        let spec = offered
            .iter()
            .find(|tool| tool.name == call.name)
            .ok_or(ToolError::NotFound)?;
        let handler = self
            .registry
            .handler(&call.name)
            .ok_or(ToolError::NotFound)?;
        let text = call.arguments.trim();
        let arguments = Json::parse(if text.is_empty() { "{}" } else { text })
            .map_err(|e| ToolError::InvalidArguments(format!("工具参数不是合法 JSON：{e}")))?;
        validate_instance(&spec.parameters, &arguments)
            .map_err(|errors| ToolError::InvalidArguments(errors.join("；")))?;
        for capability in handler.capabilities(&arguments)? {
            if !permissions_allow(&self.contract.permissions, &capability) {
                return Err(ToolError::PermissionDenied(format!(
                    "能力 {capability} 未被组合权限授予"
                )));
            }
        }
        let policy = spec.execution;
        if policy.requires_confirmation && !listener.confirm_tool_call(call) {
            return Err(ToolError::ConfirmationRequired);
        }
        if !policy.idempotent
            && !self
                .submitted
                .insert((call.name.clone(), arguments.canonical_string()))
        {
            return Err(ToolError::DuplicateCall);
        }
        Ok(Job {
            handler: Arc::clone(handler),
            arguments,
            parallel: policy.can_parallelize(),
        })
    }

    pub fn execute(
        &mut self,
        offered: &[agent_core::ToolSpec],
        calls: &[ToolCall],
        listener: &dyn SessionListener,
        cancel: &CancelToken,
    ) -> Result<Vec<ToolOutcome>, RuntimeError> {
        let mut jobs = Vec::with_capacity(calls.len());
        for call in calls {
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            listener.on_tool_call(&call.id, &call.name, &call.arguments);
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            jobs.push(self.prepare(offered, call, listener));
        }
        // FFI 的会话已在 Tokio blocking 线程上。独立同步调用共享一个按需启动的池。
        static FALLBACK: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
            Builder::new_multi_thread()
                .worker_threads(1)
                .enable_time()
                .build()
        });
        let handle = match Handle::try_current() {
            Ok(handle) => handle,
            Err(_) => FALLBACK
                .as_ref()
                .map_err(|e| RuntimeError::new("E_RUNTIME", e.to_string()))?
                .handle()
                .clone(),
        };
        let group = cancel.child();
        let result = handle.block_on(self.run_batch(jobs, &group));
        if result.is_err() {
            group.cancel();
        }
        result
    }

    async fn run_batch(
        &self,
        jobs: Vec<Result<Job, ToolError>>,
        cancel: &CancelToken,
    ) -> Result<Vec<ToolOutcome>, RuntimeError> {
        let mut outcomes = Vec::with_capacity(jobs.len());
        let mut pending = jobs.into_iter().peekable();
        let limit = self.contract.loop_decl.max_tool_output_tokens as usize;
        while let Some(next) = pending.next() {
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            match next {
                Err(error) => outcomes.push(ToolOutcome::error(error, limit)),
                Ok(job) if !job.parallel => outcomes.push(self.run_one(job, cancel, limit).await?),
                Ok(job) => {
                    let mut batch = vec![job];
                    while let Some(Ok(job)) = pending.next_if(|n| matches!(n, Ok(j) if j.parallel))
                    {
                        batch.push(job);
                    }
                    let results = stream::iter(batch)
                        .map(|j| self.run_one(j, cancel, limit))
                        .buffered(self.contract.loop_decl.max_parallel_tools as usize)
                        .try_collect::<Vec<_>>()
                        .await?;
                    outcomes.extend(results);
                }
            }
        }
        Ok(outcomes)
    }

    async fn run_one(
        &self,
        job: Job,
        cancel: &CancelToken,
        limit: usize,
    ) -> Result<ToolOutcome, RuntimeError> {
        let child = cancel.child();
        let token = child.clone();
        let gate = Arc::clone(&self.registry.execution_gate);
        let permits = Arc::clone(&self.permits);
        let run = async move {
            let permit = permits.acquire_owned().await.expect("调度器不关闭信号量");
            // 超时或取消不能强杀已进入同步代码的线程。锁与并行名额由任务持有到退出。
            let guard = if job.parallel {
                futures_util::future::Either::Left(gate.read_owned().await)
            } else {
                futures_util::future::Either::Right(gate.write_owned().await)
            };
            tokio::task::spawn_blocking(move || {
                let _guards = (guard, permit);
                if token.is_cancelled() {
                    return Err(ToolError::Cancelled);
                }
                job.handler
                    .execute(&job.arguments, &ToolContext { cancel: &token })
            })
            .await
            .unwrap_or_else(|_| Err(ToolError::Other("工具执行异常退出".into())))
        };
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(cancelled()),
            _ = tokio::time::sleep(self.timeout) => {
                child.cancel();
                Err(ToolError::Timeout(self.timeout.as_millis() as u64))
            }
            result = run => result,
        };
        match result {
            Err(ToolError::Cancelled) => Err(cancelled()),
            Err(error) => Ok(ToolOutcome::error(error, limit)),
            Ok(output) => {
                let (body, truncated) = truncate_tokens(&output.content, limit);
                Ok(ToolOutcome {
                    body,
                    truncated,
                    is_error: false,
                })
            }
        }
    }
}

fn cancelled() -> RuntimeError {
    RuntimeError::new("E_CANCELLED", "会话已取消")
}
