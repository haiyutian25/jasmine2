package com.jasmine.domain.model

import java.math.BigInteger

/**
 * 语义化版本（major.minor.patch[-prerelease]），只用来判断「发布的是不是比装的新」。
 *
 * 规则同 semver：预发布标识按点分段比较，纯数字段小于字母段，
 * 带预发布后缀的版本低于同号的正式版。
 */
internal data class SemanticVersion(
    val major: BigInteger,
    val minor: BigInteger,
    val patch: BigInteger,
    val prerelease: List<Identifier>,
) : Comparable<SemanticVersion> {
    override fun compareTo(other: SemanticVersion): Int {
        major.compareTo(other.major).takeIf { it != 0 }?.let { return it }
        minor.compareTo(other.minor).takeIf { it != 0 }?.let { return it }
        patch.compareTo(other.patch).takeIf { it != 0 }?.let { return it }
        if (prerelease.isEmpty() && other.prerelease.isNotEmpty()) return 1
        if (prerelease.isNotEmpty() && other.prerelease.isEmpty()) return -1

        for (index in 0 until minOf(prerelease.size, other.prerelease.size)) {
            val comparison = prerelease[index].compareTo(other.prerelease[index])
            if (comparison != 0) return comparison
        }
        return prerelease.size.compareTo(other.prerelease.size)
    }

    sealed interface Identifier : Comparable<Identifier> {
        data class Number(val value: BigInteger) : Identifier {
            override fun compareTo(other: Identifier): Int = when (other) {
                is Number -> value.compareTo(other.value)
                is Text -> -1
            }
        }

        data class Text(val value: String) : Identifier {
            override fun compareTo(other: Identifier): Int = when (other) {
                is Number -> 1
                is Text -> value.compareTo(other.value)
            }
        }
    }

    companion object {
        private const val MAJOR_GROUP = 1
        private const val MINOR_GROUP = 2
        private const val PATCH_GROUP = 3
        private const val PRERELEASE_GROUP = 4
        private const val SINGLE_IDENTIFIER_LENGTH = 1
        private val pattern = Regex(
            "^(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)" +
                "(?:-([0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*))?" +
                "(?:\\+([0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*))?$",
        )

        fun parseOrNull(value: String): SemanticVersion? {
            val match = pattern.matchEntire(value) ?: return null
            val prereleaseText = match.groups[PRERELEASE_GROUP]?.value ?: return SemanticVersion(
                major = BigInteger(match.groups[MAJOR_GROUP]!!.value),
                minor = BigInteger(match.groups[MINOR_GROUP]!!.value),
                patch = BigInteger(match.groups[PATCH_GROUP]!!.value),
                prerelease = emptyList(),
            )

            val identifiers = prereleaseText.split('.').map { identifier ->
                if (identifier.all(Char::isDigit)) {
                    if (
                        identifier.length > SINGLE_IDENTIFIER_LENGTH &&
                        identifier.startsWith('0')
                    ) {
                        return null
                    }
                    Identifier.Number(BigInteger(identifier))
                } else {
                    Identifier.Text(identifier)
                }
            }
            return SemanticVersion(
                major = BigInteger(match.groups[MAJOR_GROUP]!!.value),
                minor = BigInteger(match.groups[MINOR_GROUP]!!.value),
                patch = BigInteger(match.groups[PATCH_GROUP]!!.value),
                prerelease = identifiers,
            )
        }
    }
}

/** [latest] 是否比 [current] 新；任一方不是合法版本时按「没有更新」处理。 */
internal fun isNewerSemanticVersion(latest: String, current: String): Boolean {
    val latestVersion = SemanticVersion.parseOrNull(latest) ?: return false
    val currentVersion = SemanticVersion.parseOrNull(current) ?: return false
    return latestVersion > currentVersion
}
