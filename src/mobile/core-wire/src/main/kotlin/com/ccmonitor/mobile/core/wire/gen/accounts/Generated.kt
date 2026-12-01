// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedAccountsKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter
import com.squareup.moshi.JsonReader

@Suppress("UNCHECKED_CAST")
data class AccountAddArgs(
    val name: String,
    val kind: AccountKind,
    val credFile: String? = null,
    val baseUrl: String? = null,
    val key: String? = null,
    val isDefault: Boolean? = null,
    val dryRun: Boolean? = null,
    val agent: String? = null,
    val authStyle: AuthStyle? = null,
    val models: KeyModels? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountAddArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("kind", { AccountKind.ADAPTER }, optional = false, nullable = false),
            Field("credFile", { opt(Str) }, optional = true, nullable = true),
            Field("baseUrl", { opt(Str) }, optional = true, nullable = true),
            Field("key", { opt(Str) }, optional = true, nullable = true),
            Field("isDefault", { opt(Bool) }, optional = true, nullable = true),
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("authStyle", { opt(AuthStyle.ADAPTER) }, optional = true, nullable = true),
            Field("models", { opt(KeyModels.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> AccountAddArgs(a[0] as String, a[1] as AccountKind, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as Boolean?, a[6] as Boolean?, a[7] as String?, a[8] as AuthStyle?, a[9] as KeyModels?) },
            { v -> arrayOf(v.name, v.kind, v.credFile, v.baseUrl, v.key, v.isDefault, v.dryRun, v.agent, v.authStyle, v.models) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountChange(
    val applied: Boolean,
    val steps: List<String>,
    val notes: List<String>,
    val backup: String?,
    val account: AccountRef?,
    val aliasNames: List<String>,
    val keyMasked: String?,
    val keyProblem: String?,
    val aliases: List<AliasChange>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountChange> = obj(
            listOf(
            Field("applied", { Bool }, optional = false, nullable = false),
            Field("steps", { arr(Str) }, optional = false, nullable = false),
            Field("notes", { arr(Str) }, optional = false, nullable = false),
            Field("backup", { opt(Str) }, optional = false, nullable = true),
            Field("account", { opt(AccountRef.ADAPTER) }, optional = false, nullable = true),
            Field("aliasNames", { arr(Str) }, optional = false, nullable = false),
            Field("keyMasked", { opt(Str) }, optional = false, nullable = true),
            Field("keyProblem", { opt(Str) }, optional = false, nullable = true),
            Field("aliases", { arr(AliasChange.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AccountChange(a[0] as Boolean, a[1] as List<String>, a[2] as List<String>, a[3] as String?, a[4] as AccountRef?, a[5] as List<String>, a[6] as String?, a[7] as String?, a[8] as List<AliasChange>) },
            { v -> arrayOf(v.applied, v.steps, v.notes, v.backup, v.account, v.aliasNames, v.keyMasked, v.keyProblem, v.aliases) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountInitArgs(
    val name: String,
    val dryRun: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountInitArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AccountInitArgs(a[0] as String, a[1] as Boolean?) },
            { v -> arrayOf(v.name, v.dryRun) },
        )
    }
}

enum class AccountKind(val wire: String) {
    SUBSCRIPTION("subscription"),
    API_KEY("api-key"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AccountKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountLoginCmd(
    val cmd: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountLoginCmd> = obj(
            listOf(
            Field("cmd", { Str }, optional = false, nullable = false),
            ),
            { a -> AccountLoginCmd(a[0] as String) },
            { v -> arrayOf(v.cmd) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpChoice(
    val from: String?,
    val holders: List<String>,
    val gone: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpChoice> = obj(
            listOf(
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("holders", { arr(Str) }, optional = false, nullable = false),
            Field("gone", { Bool }, optional = false, nullable = false),
            ),
            { a -> AccountMcpChoice(a[0] as String?, a[1] as List<String>, a[2] as Boolean) },
            { v -> arrayOf(v.from, v.holders, v.gone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpConflict(
    val name: String,
    val agent: String? = null,
    val agentSaid: String? = null,
    val choices: List<AccountMcpChoice>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpConflict> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("agentSaid", { opt(Str) }, optional = true, nullable = true),
            Field("choices", { arr(AccountMcpChoice.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AccountMcpConflict(a[0] as String, a[1] as String?, a[2] as String?, a[3] as List<AccountMcpChoice>) },
            { v -> arrayOf(v.name, v.agent, v.agentSaid, v.choices) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpNameArgs(
    val name: String,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpNameArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AccountMcpNameArgs(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.name, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpPickArgs(
    val name: String,
    val from: String? = null,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpPickArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("from", { opt(Str) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AccountMcpPickArgs(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.name, v.from, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpServer(
    val name: String,
    val agent: String? = null,
    val agentSaid: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpServer> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("agentSaid", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AccountMcpServer(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.name, v.agent, v.agentSaid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpSyncArgs(
    val on: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpSyncArgs> = obj(
            listOf(
            Field("on", { Bool }, optional = false, nullable = false),
            ),
            { a -> AccountMcpSyncArgs(a[0] as Boolean) },
            { v -> arrayOf(v.on) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountMcpView(
    val enabled: Boolean,
    val sync: Boolean,
    val servers: List<AccountMcpServer>,
    val conflicts: List<AccountMcpConflict>,
    val changed: List<String>,
    val notes: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountMcpView> = obj(
            listOf(
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("sync", { Bool }, optional = false, nullable = false),
            Field("servers", { arr(AccountMcpServer.ADAPTER) }, optional = false, nullable = false),
            Field("conflicts", { arr(AccountMcpConflict.ADAPTER) }, optional = false, nullable = false),
            Field("changed", { arr(Str) }, optional = false, nullable = false),
            Field("notes", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> AccountMcpView(a[0] as Boolean, a[1] as Boolean, a[2] as List<AccountMcpServer>, a[3] as List<AccountMcpConflict>, a[4] as List<String>, a[5] as List<String>) },
            { v -> arrayOf(v.enabled, v.sync, v.servers, v.conflicts, v.changed, v.notes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountNameArgs(
    val name: String,
    val dryRun: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountNameArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AccountNameArgs(a[0] as String, a[1] as Boolean?) },
            { v -> arrayOf(v.name, v.dryRun) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountRef(
    val name: String,
    val configDir: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountRef> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("configDir", { Str }, optional = false, nullable = false),
            ),
            { a -> AccountRef(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.name, v.configDir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountRemoveArgs(
    val name: String,
    val force: Boolean? = null,
    val dryRun: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountRemoveArgs> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("force", { opt(Bool) }, optional = true, nullable = true),
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AccountRemoveArgs(a[0] as String, a[1] as Boolean?, a[2] as Boolean?) },
            { v -> arrayOf(v.name, v.force, v.dryRun) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountRepairArgs(
    val dryRun: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountRepairArgs> = obj(
            listOf(
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AccountRepairArgs(a[0] as Boolean?) },
            { v -> arrayOf(v.dryRun) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountRollbackArgs(
    val backup: String,
    val dryRun: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountRollbackArgs> = obj(
            listOf(
            Field("backup", { Str }, optional = false, nullable = false),
            Field("dryRun", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AccountRollbackArgs(a[0] as String, a[1] as Boolean?) },
            { v -> arrayOf(v.backup, v.dryRun) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountsListReq(
    val agent: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountsListReq> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            ),
            { a -> AccountsListReq(a[0] as String) },
            { v -> arrayOf(v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasChange(
    val path: String,
    val changed: Boolean,
    val added: List<String>,
    val removed: List<String>,
    val skipped: List<String>,
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasChange> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("changed", { Bool }, optional = false, nullable = false),
            Field("added", { arr(Str) }, optional = false, nullable = false),
            Field("removed", { arr(Str) }, optional = false, nullable = false),
            Field("skipped", { arr(Str) }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> AliasChange(a[0] as String, a[1] as Boolean, a[2] as List<String>, a[3] as List<String>, a[4] as List<String>, a[5] as String?) },
            { v -> arrayOf(v.path, v.changed, v.added, v.removed, v.skipped, v.note) },
        )
    }
}

enum class CheckLevel(val wire: String) {
    OK("ok"),
    WARN("warn"),
    FAIL("fail"),
    SKIP("skip"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<CheckLevel> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Fact(
    val account: String,
    val kind: QuotaKind,
    val windows: List<WinFact>,
    val login: LoginState,
    val blocked: FactBlocked? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Fact> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("windows", { arr(WinFact.ADAPTER) }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("blocked", { opt(FactBlocked.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> Fact(a[0] as String, a[1] as QuotaKind, a[2] as List<WinFact>, a[3] as LoginState, a[4] as FactBlocked?) },
            { v -> arrayOf(v.account, v.kind, v.windows, v.login, v.blocked) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactBlocked(
    val why: FactWhy,
    val until: Long? = null,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactBlocked> = obj(
            listOf(
            Field("why", { FactWhy.ADAPTER }, optional = false, nullable = false),
            Field("until", { opt(U64) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> FactBlocked(a[0] as FactWhy, a[1] as Long?, a[2] as String) },
            { v -> arrayOf(v.why, v.until, v.text) },
        )
    }
}

enum class FactWhy(val wire: String) {
    REFUSED("refused"),
    OVERAGE("overage"),
    USED("used"),
    LOGIN("login"),
    KEY("key"),
    BASE_UNTOUCHED("baseUntouched"),
    BILLING("billing"),
    KEY_REJECTED("keyRejected"),
    LOCAL("local"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FactWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FilewinBusy(
    val unsaved: Int,
    val running: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilewinBusy> = obj(
            listOf(
            Field("unsaved", { Int32 }, optional = false, nullable = false),
            Field("running", { Int32 }, optional = false, nullable = false),
            ),
            { a -> FilewinBusy(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.unsaved, v.running) },
        )
    }
}

enum class InterruptAct(val wire: String) {
    STOP("stop"),
    RESTART("restart"),
    UPDATE("update"),
    UNINSTALL("uninstall"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<InterruptAct> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class KeySetReq(
    val configDir: String,
    val key: String? = null,
    val baseUrl: String? = null,
    val authStyle: AuthStyle? = null,
    val models: KeyModels? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<KeySetReq> = obj(
            listOf(
            Field("configDir", { Str }, optional = false, nullable = false),
            Field("key", { opt(Str) }, optional = true, nullable = true),
            Field("baseUrl", { opt(Str) }, optional = true, nullable = true),
            Field("authStyle", { opt(AuthStyle.ADAPTER) }, optional = true, nullable = true),
            Field("models", { opt(KeyModels.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> KeySetReq(a[0] as String, a[1] as String?, a[2] as String?, a[3] as AuthStyle?, a[4] as KeyModels?) },
            { v -> arrayOf(v.configDir, v.key, v.baseUrl, v.authStyle, v.models) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginAccountReq(
    val agent: String? = null,
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginAccountReq> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> LoginAccountReq(a[0] as String?, a[1] as String) },
            { v -> arrayOf(v.agent, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginAgain(
    val again: LoginAgainHow,
    val terminal: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginAgain> = obj(
            listOf(
            Field("again", { LoginAgainHow.ADAPTER }, optional = false, nullable = false),
            Field("terminal", { Bool }, optional = false, nullable = false),
            ),
            { a -> LoginAgain(a[0] as LoginAgainHow, a[1] as Boolean) },
            { v -> arrayOf(v.again, v.terminal) },
        )
    }
}

enum class LoginAgainHow(val wire: String) {
    PASTE("paste"),
    RESTART("restart"),
    NONE("none"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LoginAgainHow> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginCancelReq(
    val job: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginCancelReq> = obj(
            listOf(
            Field("job", { Str }, optional = false, nullable = false),
            ),
            { a -> LoginCancelReq(a[0] as String) },
            { v -> arrayOf(v.job) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginCancelled(
    val was: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginCancelled> = obj(
            listOf(
            Field("was", { Bool }, optional = false, nullable = false),
            ),
            { a -> LoginCancelled(a[0] as Boolean) },
            { v -> arrayOf(v.was) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginDone(
    val target: LoginStartReq,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginDone> = obj(
            listOf(
            Field("target", { LoginStartReq.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> LoginDone(a[0] as LoginStartReq) },
            { v -> arrayOf(v.target) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginFinishReq(
    val job: String,
    val pasted: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginFinishReq> = obj(
            listOf(
            Field("job", { Str }, optional = false, nullable = false),
            Field("pasted", { Str }, optional = false, nullable = false),
            ),
            { a -> LoginFinishReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.job, v.pasted) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginSignedOut(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginSignedOut> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> LoginSignedOut(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

sealed interface LoginStartArgs {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    val browserHere: Boolean?

    val agent: String?

    val account: String?

    @Suppress("UNCHECKED_CAST")
    data class Account(
        override val browserHere: Boolean? = null,
        override val agent: String? = null,
        override val account: String,
    ) : LoginStartArgs, Ordered {
        override val kind: String get() = "account"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Mcp(
        override val browserHere: Boolean? = null,
        override val agent: String,
        override val account: String?,
        val server: String,
        val projectDir: String?,
    ) : LoginStartArgs, Ordered {
        override val kind: String get() = "mcp"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LoginStartArgs> =
            tagged<LoginStartArgs>(
                "kind",
                listOf(
                Variant("account", LoginStartArgs.Account::class.java, obj(
                        listOf(
                        Field("browserHere", { opt(Bool) }, optional = true, nullable = true),
                        Field("kind", { tag("account") }, optional = false, nullable = false),
                        Field("agent", { opt(Str) }, optional = true, nullable = true),
                        Field("account", { Str }, optional = false, nullable = false),
                        ),
                        { a -> LoginStartArgs.Account(a[0] as Boolean?, a[2] as String?, a[3] as String) },
                        { v -> arrayOf(v.browserHere, "account", v.agent, v.account) },
                    )),
                Variant("mcp", LoginStartArgs.Mcp::class.java, obj(
                        listOf(
                        Field("browserHere", { opt(Bool) }, optional = true, nullable = true),
                        Field("kind", { tag("mcp") }, optional = false, nullable = false),
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("account", { opt(Str) }, optional = false, nullable = true),
                        Field("server", { Str }, optional = false, nullable = false),
                        Field("projectDir", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LoginStartArgs.Mcp(a[0] as Boolean?, a[2] as String, a[3] as String?, a[4] as String, a[5] as String?) },
                        { v -> arrayOf(v.browserHere, "mcp", v.agent, v.account, v.server, v.projectDir) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginStarted(
    val job: String,
    val url: String,
    val paste: PasteKind,
    val code: String?,
    val auto: Boolean,
    val opened: Boolean,
    val elsewhere: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginStarted> = obj(
            listOf(
            Field("job", { Str }, optional = false, nullable = false),
            Field("url", { Str }, optional = false, nullable = false),
            Field("paste", { PasteKind.ADAPTER }, optional = false, nullable = false),
            Field("code", { opt(Str) }, optional = false, nullable = true),
            Field("auto", { Bool }, optional = false, nullable = false),
            Field("opened", { Bool }, optional = false, nullable = false),
            Field("elsewhere", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> LoginStarted(a[0] as String, a[1] as String, a[2] as PasteKind, a[3] as String?, a[4] as Boolean, a[5] as Boolean, a[6] as String?) },
            { v -> arrayOf(v.job, v.url, v.paste, v.code, v.auto, v.opened, v.elsewhere) },
        )
    }
}

enum class LoginState(val wire: String) {
    OK("ok"),
    NEEDS_LOGIN("needsLogin"),
    NEEDS_KEY("needsKey"),
    BASE_UNTOUCHED("baseUntouched"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LoginState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LoginStatusRead(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LoginStatusRead> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> LoginStatusRead(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineInterruptsReply(
    val relayedSessions: Int?,
    val relayedMaybe: Int,
    val liveStreams: Int,
    val forwards: Int,
    val rows: List<InterruptRow>,
    val confirm: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineInterruptsReply> = obj(
            listOf(
            Field("relayedSessions", { opt(Int32) }, optional = false, nullable = true),
            Field("relayedMaybe", { Int32 }, optional = false, nullable = false),
            Field("liveStreams", { Int32 }, optional = false, nullable = false),
            Field("forwards", { Int32 }, optional = false, nullable = false),
            Field("rows", { arr(InterruptRow.ADAPTER) }, optional = false, nullable = false),
            Field("confirm", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> MachineInterruptsReply(a[0] as Int?, a[1] as Int, a[2] as Int, a[3] as Int, a[4] as List<InterruptRow>, a[5] as String?) },
            { v -> arrayOf(v.relayedSessions, v.relayedMaybe, v.liveStreams, v.forwards, v.rows, v.confirm) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineInterruptsReq(
    val machine: String? = null,
    val appExit: Boolean? = null,
    val fleet: Boolean? = null,
    val act: InterruptAct? = null,
    val files: FilewinBusy? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineInterruptsReq> = obj(
            listOf(
            Field("machine", { opt(Str) }, optional = true, nullable = true),
            Field("appExit", { opt(Bool) }, optional = true, nullable = true),
            Field("fleet", { opt(Bool) }, optional = true, nullable = true),
            Field("act", { opt(InterruptAct.ADAPTER) }, optional = true, nullable = true),
            Field("files", { opt(FilewinBusy.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> MachineInterruptsReq(a[0] as String?, a[1] as Boolean?, a[2] as Boolean?, a[3] as InterruptAct?, a[4] as FilewinBusy?) },
            { v -> arrayOf(v.machine, v.appExit, v.fleet, v.act, v.files) },
        )
    }
}

enum class PasteKind(val wire: String) {
    CODE("code"),
    REDIRECT_URL("redirectUrl"),
    SHOW_CODE("showCode"),
    NO_PASTE("noPaste"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PasteKind> = enumOf(entries) { it.wire }
    }
}

enum class ProbeFrom(val wire: String) {
    USAGE("usage"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProbeFrom> = enumOf(entries) { it.wire }
    }
}

enum class ProbeState(val wire: String) {
    READ("read"),
    UNREADABLE("unreadable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProbeState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Probed(
    val agent: String,
    val account: String,
    val from: ProbeFrom,
    val now: Long,
    val state: ProbeState,
    val reason: String?,
    val windows: List<QuotaWindow>,
    val path: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Probed> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("from", { ProbeFrom.ADAPTER }, optional = false, nullable = false),
            Field("now", { U64 }, optional = false, nullable = false),
            Field("state", { ProbeState.ADAPTER }, optional = false, nullable = false),
            Field("reason", { opt(Str) }, optional = false, nullable = true),
            Field("windows", { arr(QuotaWindow.ADAPTER) }, optional = false, nullable = false),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> Probed(a[0] as String, a[1] as String, a[2] as ProbeFrom, a[3] as Long, a[4] as ProbeState, a[5] as String?, a[6] as List<QuotaWindow>, a[7] as String?) },
            { v -> arrayOf(v.agent, v.account, v.from, v.now, v.state, v.reason, v.windows, v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaAccount(
    val rows: List<List<QuotaCell>>,
    val sampled: String,
    val warm: QuotaWarm,
    val agent: String,
    val account: String,
    val kind: QuotaKind,
    val state: QuotaState,
    val stale: Boolean,
    val slots: List<SlotShow>,
    val login: LoginState,
    val windows: List<WindowShow>? = null,
    val usage: Usage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaAccount> = obj(
            listOf(
            Field("rows", { arr(arr(QuotaCell.ADAPTER)) }, optional = false, nullable = false),
            Field("sampled", { Str }, optional = false, nullable = false),
            Field("warm", { QuotaWarm.ADAPTER }, optional = false, nullable = false),
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("state", { QuotaState.ADAPTER }, optional = false, nullable = false),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("slots", { arr(SlotShow.ADAPTER) }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("windows", { opt(arr(WindowShow.ADAPTER)) }, optional = true, nullable = true),
            Field("usage", { Usage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaAccount(a[0] as List<List<QuotaCell>>, a[1] as String, a[2] as QuotaWarm, a[3] as String, a[4] as String, a[5] as QuotaKind, a[6] as QuotaState, a[7] as Boolean, a[8] as List<SlotShow>, a[9] as LoginState, a[10] as List<WindowShow>?, a[11] as Usage) },
            { v -> arrayOf(v.rows, v.sampled, v.warm, v.agent, v.account, v.kind, v.state, v.stale, v.slots, v.login, v.windows, v.usage) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaCandidate(
    val agent: String,
    val account: String,
    val kind: QuotaKind,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaCandidate> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaCandidate(a[0] as String, a[1] as String, a[2] as QuotaKind) },
            { v -> arrayOf(v.agent, v.account, v.kind) },
        )
    }
}

enum class QuotaKind(val wire: String) {
    SUB("sub"),
    API("api"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaNames(
    val slots: Map<String, String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaNames> = obj(
            listOf(
            Field("slots", { dict(Str) }, optional = false, nullable = false),
            ),
            { a -> QuotaNames(a[0] as Map<String, String>) },
            { v -> arrayOf(v.slots) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaProbeReq(
    val agent: String,
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaProbeReq> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> QuotaProbeReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.agent, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaRead(
    val state: QuotaReadState,
    val reason: String?,
    val detail: String?,
    val path: String?,
    val now: Long,
    val accounts: List<QuotaAccount>,
    val unseen: List<QuotaUnseen>,
    val candidates: List<QuotaCandidate>,
    val text: String?,
    val names: QuotaNames,
    val verdict: QuotaVerdict?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaRead> = obj(
            listOf(
            Field("state", { QuotaReadState.ADAPTER }, optional = false, nullable = false),
            Field("reason", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("now", { U64 }, optional = false, nullable = false),
            Field("accounts", { arr(QuotaAccount.ADAPTER) }, optional = false, nullable = false),
            Field("unseen", { arr(QuotaUnseen.ADAPTER) }, optional = false, nullable = false),
            Field("candidates", { arr(QuotaCandidate.ADAPTER) }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("names", { QuotaNames.ADAPTER }, optional = false, nullable = false),
            Field("verdict", { opt(QuotaVerdict.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> QuotaRead(a[0] as QuotaReadState, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as Long, a[5] as List<QuotaAccount>, a[6] as List<QuotaUnseen>, a[7] as List<QuotaCandidate>, a[8] as String?, a[9] as QuotaNames, a[10] as QuotaVerdict?) },
            { v -> arrayOf(v.state, v.reason, v.detail, v.path, v.now, v.accounts, v.unseen, v.candidates, v.text, v.names, v.verdict) },
        )
    }
}

data object QuotaReadReq {
    val ADAPTER: JsonAdapter<QuotaReadReq> = obj(emptyList(), { QuotaReadReq }, { emptyArray() })
}

enum class QuotaReadState(val wire: String) {
    PRESENT("present"),
    ABSENT("absent"),
    UNREADABLE("unreadable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaReadState> = enumOf(entries) { it.wire }
    }
}

enum class QuotaSource(val wire: String) {
    HEADERS("headers"),
    USAGE("usage"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaSource> = enumOf(entries) { it.wire }
    }
}

enum class QuotaState(val wire: String) {
    OK("ok"),
    NEAR("near"),
    REFUSED("refused"),
    OVERAGE_IN_USE("overageInUse"),
    UNSEEN("unseen"),
    RESET_SINCE_SEEN("resetSinceSeen"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaUnseen(
    val rows: List<List<QuotaCell>>,
    val warm: QuotaWarm,
    val agent: String,
    val account: String,
    val kind: QuotaKind,
    val login: LoginState,
    val usage: QuotaUnseenUsage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaUnseen> = obj(
            listOf(
            Field("rows", { arr(arr(QuotaCell.ADAPTER)) }, optional = false, nullable = false),
            Field("warm", { QuotaWarm.ADAPTER }, optional = false, nullable = false),
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("usage", { QuotaUnseenUsage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaUnseen(a[0] as List<List<QuotaCell>>, a[1] as QuotaWarm, a[2] as String, a[3] as String, a[4] as QuotaKind, a[5] as LoginState, a[6] as QuotaUnseenUsage) },
            { v -> arrayOf(v.rows, v.warm, v.agent, v.account, v.kind, v.login, v.usage) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaUnseenUsage(
    val slot: String? = null,
    val window: String? = null,
    val value: String,
    val text: String,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaUnseenUsage> = obj(
            listOf(
            Field("slot", { opt(Str) }, optional = true, nullable = true),
            Field("window", { opt(Str) }, optional = true, nullable = true),
            Field("value", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaUnseenUsage(a[0] as String?, a[1] as String?, a[2] as String, a[3] as String, a[4] as Tone) },
            { v -> arrayOf(v.slot, v.window, v.value, v.text, v.tone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaVerdict(
    val text: String,
    val sub: String?,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaVerdict> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("sub", { opt(Str) }, optional = false, nullable = true),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaVerdict(a[0] as String, a[1] as String?, a[2] as Tone) },
            { v -> arrayOf(v.text, v.sub, v.tone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaWarm(
    val act: QuotaWarmAct,
    val at: Long? = null,
    val atText: String? = null,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaWarm> = obj(
            listOf(
            Field("act", { QuotaWarmAct.ADAPTER }, optional = false, nullable = false),
            Field("at", { opt(Lng) }, optional = true, nullable = true),
            Field("atText", { opt(Str) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> QuotaWarm(a[0] as QuotaWarmAct, a[1] as Long?, a[2] as String?, a[3] as String) },
            { v -> arrayOf(v.act, v.at, v.atText, v.text) },
        )
    }
}

enum class QuotaWarmAct(val wire: String) {
    SEND("send"),
    WAIT("wait"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaWarmAct> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaWarmReq(
    val agent: String,
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaWarmReq> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> QuotaWarmReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.agent, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaWindow(
    val name: String,
    val used: Double? = null,
    val resetsAt: Long? = null,
    val warnedAt: Double? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaWindow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("used", { opt(Dbl) }, optional = true, nullable = true),
            Field("resetsAt", { opt(U64) }, optional = true, nullable = true),
            Field("warnedAt", { opt(Dbl) }, optional = true, nullable = true),
            ),
            { a -> QuotaWindow(a[0] as String, a[1] as Double?, a[2] as Long?, a[3] as Double?) },
            { v -> arrayOf(v.name, v.used, v.resetsAt, v.warnedAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotAccount(
    val plate: RotPlate,
    val meters: List<RotMeter>,
    val account: String,
    val kind: QuotaKind,
    val windows: List<WinFact>,
    val login: LoginState,
    val blocked: FactBlocked? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotAccount> = obj(
            listOf(
            Field("plate", { RotPlate.ADAPTER }, optional = false, nullable = false),
            Field("meters", { arr(RotMeter.ADAPTER) }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("windows", { arr(WinFact.ADAPTER) }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("blocked", { opt(FactBlocked.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> RotAccount(a[0] as RotPlate, a[1] as List<RotMeter>, a[2] as String, a[3] as QuotaKind, a[4] as List<WinFact>, a[5] as LoginState, a[6] as FactBlocked?) },
            { v -> arrayOf(v.plate, v.meters, v.account, v.kind, v.windows, v.login, v.blocked) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotBadCell(
    val cell: String,
    val code: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotBadCell> = obj(
            listOf(
            Field("cell", { Str }, optional = false, nullable = false),
            Field("code", { Str }, optional = false, nullable = false),
            ),
            { a -> RotBadCell(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.cell, v.code) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotBadStrategy(
    val line: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotBadStrategy> = obj(
            listOf(
            Field("line", { opt(Lng) }, optional = true, nullable = true),
            ),
            { a -> RotBadStrategy(a[0] as Long?) },
            { v -> arrayOf(v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotBoard(
    val all: List<RotCell>,
    val rows: List<RotRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotBoard> = obj(
            listOf(
            Field("all", { arr(RotCell.ADAPTER) }, optional = false, nullable = false),
            Field("rows", { arr(RotRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotBoard(a[0] as List<RotCell>, a[1] as List<RotRow>) },
            { v -> arrayOf(v.all, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotCan(
    val reorder: Boolean,
    val off: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotCan> = obj(
            listOf(
            Field("reorder", { Bool }, optional = false, nullable = false),
            Field("off", { Bool }, optional = false, nullable = false),
            ),
            { a -> RotCan(a[0] as Boolean, a[1] as Boolean) },
            { v -> arrayOf(v.reorder, v.off) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotCell(
    val key: String,
    val kind: RotFormKind,
    val window: String? = null,
    val label: String,
    val help: String? = null,
    val v: Raw,
    val num: Double? = null,
    val from: RotFrom,
    val nullable: String? = null,
    val choices: List<RotChoice>? = null,
    val min: Double? = null,
    val max: Double? = null,
    val segs: List<RotDaySeg>? = null,
    val lead: String? = null,
    val under: String? = null,
    val same: String? = null,
    val reset: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotCell> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("kind", { RotFormKind.ADAPTER }, optional = false, nullable = false),
            Field("window", { opt(Str) }, optional = true, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("help", { opt(Str) }, optional = true, nullable = true),
            Field("v", { RawJson }, optional = false, nullable = false),
            Field("num", { opt(Dbl) }, optional = true, nullable = true),
            Field("from", { RotFrom.ADAPTER }, optional = false, nullable = false),
            Field("nullable", { opt(Str) }, optional = true, nullable = true),
            Field("choices", { opt(arr(RotChoice.ADAPTER)) }, optional = true, nullable = true),
            Field("min", { opt(Dbl) }, optional = true, nullable = true),
            Field("max", { opt(Dbl) }, optional = true, nullable = true),
            Field("segs", { opt(arr(RotDaySeg.ADAPTER)) }, optional = true, nullable = true),
            Field("lead", { opt(Str) }, optional = true, nullable = true),
            Field("under", { opt(Str) }, optional = true, nullable = true),
            Field("same", { opt(Str) }, optional = true, nullable = true),
            Field("reset", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> RotCell(a[0] as String, a[1] as RotFormKind, a[2] as String?, a[3] as String, a[4] as String?, a[5] as Raw, a[6] as Double?, a[7] as RotFrom, a[8] as String?, a[9] as List<RotChoice>?, a[10] as Double?, a[11] as Double?, a[12] as List<RotDaySeg>?, a[13] as String?, a[14] as String?, a[15] as String?, a[16] as Boolean?) },
            { v -> arrayOf(v.key, v.kind, v.window, v.label, v.help, v.v, v.num, v.from, v.nullable, v.choices, v.min, v.max, v.segs, v.lead, v.under, v.same, v.reset) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotChoice(
    val v: String,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotChoice> = obj(
            listOf(
            Field("v", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> RotChoice(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.v, v.label) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotDaySeg(
    val from: Long,
    val to: Long,
    val fromText: String,
    val toText: String,
    val v: Double,
    val text: String,
    val tip: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotDaySeg> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("to", { U64 }, optional = false, nullable = false),
            Field("fromText", { Str }, optional = false, nullable = false),
            Field("toText", { Str }, optional = false, nullable = false),
            Field("v", { Dbl }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("tip", { Str }, optional = false, nullable = false),
            ),
            { a -> RotDaySeg(a[0] as Long, a[1] as Long, a[2] as String, a[3] as String, a[4] as Double, a[5] as String, a[6] as String) },
            { v -> arrayOf(v.from, v.to, v.fromText, v.toText, v.v, v.text, v.tip) },
        )
    }
}

data object RotDone {
    val ADAPTER: JsonAdapter<RotDone> = obj(emptyList(), { RotDone }, { emptyArray() })
}

sealed interface RotEdit {
    data class Set(
        val value: RotEditSetValue,
    ) : RotEdit
    data class Reset(
        val value: RotEditResetValue,
    ) : RotEdit
    data class Seg(
        val value: RotEditSegValue,
    ) : RotEdit
    data class Same(
        val value: RotEditSameValue,
    ) : RotEdit
    data class Move(
        val value: RotEditMoveValue,
    ) : RotEdit
    data class Add(
        val value: RotEditAddValue,
    ) : RotEdit
    data class Remove(
        val value: RotEditRemoveValue,
    ) : RotEdit
    data class Prune(
        val value: RotEditPruneValue,
    ) : RotEdit

    companion object {
        val ADAPTER: JsonAdapter<RotEdit> =
            external<RotEdit>(
                listOf(
                Ext("set", RotEdit.Set::class.java, { RotEditSetValue.ADAPTER }, { RotEdit.Set(it as RotEditSetValue) }, { (it as RotEdit.Set).value }),
                Ext("reset", RotEdit.Reset::class.java, { RotEditResetValue.ADAPTER }, { RotEdit.Reset(it as RotEditResetValue) }, { (it as RotEdit.Reset).value }),
                Ext("seg", RotEdit.Seg::class.java, { RotEditSegValue.ADAPTER }, { RotEdit.Seg(it as RotEditSegValue) }, { (it as RotEdit.Seg).value }),
                Ext("same", RotEdit.Same::class.java, { RotEditSameValue.ADAPTER }, { RotEdit.Same(it as RotEditSameValue) }, { (it as RotEdit.Same).value }),
                Ext("move", RotEdit.Move::class.java, { RotEditMoveValue.ADAPTER }, { RotEdit.Move(it as RotEditMoveValue) }, { (it as RotEdit.Move).value }),
                Ext("add", RotEdit.Add::class.java, { RotEditAddValue.ADAPTER }, { RotEdit.Add(it as RotEditAddValue) }, { (it as RotEdit.Add).value }),
                Ext("remove", RotEdit.Remove::class.java, { RotEditRemoveValue.ADAPTER }, { RotEdit.Remove(it as RotEditRemoveValue) }, { (it as RotEdit.Remove).value }),
                Ext("prune", RotEdit.Prune::class.java, { RotEditPruneValue.ADAPTER }, { RotEdit.Prune(it as RotEditPruneValue) }, { (it as RotEdit.Prune).value }),
                ),
            )
    }
}

enum class RotFormKind(val wire: String) {
    PERCENT("percent"),
    MINUTES("minutes"),
    TOGGLE("toggle"),
    CHOICE("choice"),
    DAY_SEGMENTS("daySegments"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RotFormKind> = enumOf(entries) { it.wire }
    }
}

enum class RotFrom(val wire: String) {
    OWN("own"),
    ALL("all"),
    DEFAULT("default"),
    SAME("same"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RotFrom> = enumOf(entries) { it.wire }
    }
}

enum class RotGroup(val wire: String) {
    USE("use"),
    NEXT("next"),
    OUT("out"),
    OFF("off"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RotGroup> = enumOf(entries) { it.wire }
    }
}

sealed interface RotHint {
    /** 判别格（`k`）那个词。 */
    val k: String

    @Suppress("UNCHECKED_CAST")
    data class Hold(
        val account: String? = null,
    ) : RotHint, Ordered {
        override val k: String get() = "hold"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class StrategyError(
        val error: RotStrategyError,
    ) : RotHint, Ordered {
        override val k: String get() = "strategyError"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class TzUnknown(
        val zone: String,
    ) : RotHint, Ordered {
        override val k: String get() = "tzUnknown"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class OldScripts(
        val n: Long,
        val files: List<RotOldFile>,
    ) : RotHint, Ordered {
        override val k: String get() = "oldScripts"
        override var wireOrder: IntArray? = null
    }
    data object Newer : RotHint {
        override val k: String get() = "newer"
    }
    @Suppress("UNCHECKED_CAST")
    data class Older(
        val n: Long,
    ) : RotHint, Ordered {
        override val k: String get() = "older"
        override var wireOrder: IntArray? = null
    }
    data object WordsBad : RotHint {
        override val k: String get() = "wordsBad"
    }
    @Suppress("UNCHECKED_CAST")
    data class BookUnreadable(
        val text: String,
    ) : RotHint, Ordered {
        override val k: String get() = "bookUnreadable"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<RotHint> =
            tagged<RotHint>(
                "k",
                listOf(
                Variant("hold", RotHint.Hold::class.java, obj(
                        listOf(
                        Field("k", { tag("hold") }, optional = false, nullable = false),
                        Field("account", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> RotHint.Hold(a[1] as String?) },
                        { v -> arrayOf("hold", v.account) },
                    )),
                Variant("strategyError", RotHint.StrategyError::class.java, obj(
                        listOf(
                        Field("k", { tag("strategyError") }, optional = false, nullable = false),
                        Field("error", { RotStrategyError.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> RotHint.StrategyError(a[1] as RotStrategyError) },
                        { v -> arrayOf("strategyError", v.error) },
                    )),
                Variant("tzUnknown", RotHint.TzUnknown::class.java, obj(
                        listOf(
                        Field("k", { tag("tzUnknown") }, optional = false, nullable = false),
                        Field("zone", { Str }, optional = false, nullable = false),
                        ),
                        { a -> RotHint.TzUnknown(a[1] as String) },
                        { v -> arrayOf("tzUnknown", v.zone) },
                    )),
                Variant("oldScripts", RotHint.OldScripts::class.java, obj(
                        listOf(
                        Field("k", { tag("oldScripts") }, optional = false, nullable = false),
                        Field("n", { Lng }, optional = false, nullable = false),
                        Field("files", { arr(RotOldFile.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> RotHint.OldScripts(a[1] as Long, a[2] as List<RotOldFile>) },
                        { v -> arrayOf("oldScripts", v.n, v.files) },
                    )),
                Variant("newer", RotHint.Newer::class.java, obj(
                        listOf(
                        Field("k", { tag("newer") }, optional = false, nullable = false),
                        ),
                        { RotHint.Newer },
                        { arrayOf("newer") },
                    )),
                Variant("older", RotHint.Older::class.java, obj(
                        listOf(
                        Field("k", { tag("older") }, optional = false, nullable = false),
                        Field("n", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> RotHint.Older(a[1] as Long) },
                        { v -> arrayOf("older", v.n) },
                    )),
                Variant("wordsBad", RotHint.WordsBad::class.java, obj(
                        listOf(
                        Field("k", { tag("wordsBad") }, optional = false, nullable = false),
                        ),
                        { RotHint.WordsBad },
                        { arrayOf("wordsBad") },
                    )),
                Variant("bookUnreadable", RotHint.BookUnreadable::class.java, obj(
                        listOf(
                        Field("k", { tag("bookUnreadable") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        ),
                        { a -> RotHint.BookUnreadable(a[1] as String) },
                        { v -> arrayOf("bookUnreadable", v.text) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotHintAct(
    val does: RotHintDo,
    val label: String,
    val tip: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotHintAct> = obj(
            listOf(
            Field("does", { RotHintDo.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("tip", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotHintAct(a[0] as RotHintDo, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.does, v.label, v.tip) },
        )
    }
}

sealed interface RotHintDo {
    /** 判别格（`k`）那个词。 */
    val k: String

    @Suppress("UNCHECKED_CAST")
    data class Code(
        val path: String,
    ) : RotHintDo, Ordered {
        override val k: String get() = "code"
        override var wireOrder: IntArray? = null
    }
    data object Rewrite : RotHintDo {
        override val k: String get() = "rewrite"
    }

    companion object {
        val ADAPTER: JsonAdapter<RotHintDo> =
            tagged<RotHintDo>(
                "k",
                listOf(
                Variant("code", RotHintDo.Code::class.java, obj(
                        listOf(
                        Field("k", { tag("code") }, optional = false, nullable = false),
                        Field("path", { Str }, optional = false, nullable = false),
                        ),
                        { a -> RotHintDo.Code(a[1] as String) },
                        { v -> arrayOf("code", v.path) },
                    )),
                Variant("rewrite", RotHintDo.Rewrite::class.java, obj(
                        listOf(
                        Field("k", { tag("rewrite") }, optional = false, nullable = false),
                        ),
                        { RotHintDo.Rewrite },
                        { arrayOf("rewrite") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotInUse(
    val sids: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotInUse> = obj(
            listOf(
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> RotInUse(a[0] as List<String>) },
            { v -> arrayOf(v.sids) },
        )
    }
}

sealed interface RotJoin {
    data class Text(
        val value: RotJoinTextValue,
    ) : RotJoin
    data class Obj(
        val value: RotJoinObjValue,
    ) : RotJoin

    companion object {
        val ADAPTER: JsonAdapter<RotJoin> =
            byToken<RotJoin>(
                listOf(
                Tok(JsonReader.Token.STRING, RotJoin.Text::class.java, { RotJoinTextValue.ADAPTER }, { RotJoin.Text(it as RotJoinTextValue) }, { (it as RotJoin.Text).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, RotJoin.Obj::class.java, { RotJoinObjValue.ADAPTER }, { RotJoin.Obj(it as RotJoinObjValue) }, { (it as RotJoin.Obj).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotJoinChoice(
    val value: RotJoin?,
    val label: String,
    val shown: String,
    val enabled: Boolean,
    val why: String? = null,
    val head: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotJoinChoice> = obj(
            listOf(
            Field("value", { opt(RotJoin.ADAPTER) }, optional = false, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("shown", { Str }, optional = false, nullable = false),
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("head", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotJoinChoice(a[0] as RotJoin?, a[1] as String, a[2] as String, a[3] as Boolean, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.value, v.label, v.shown, v.enabled, v.why, v.head) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotJoinRow(
    val value: RotJoin?,
    val choices: List<RotJoinChoice>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotJoinRow> = obj(
            listOf(
            Field("value", { opt(RotJoin.ADAPTER) }, optional = false, nullable = true),
            Field("choices", { arr(RotJoinChoice.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotJoinRow(a[0] as RotJoin?, a[1] as List<RotJoinChoice>) },
            { v -> arrayOf(v.value, v.choices) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotLine(
    val account: String,
    val group: RotGroup,
    val state: String,
    val why: String? = null,
    val movable: Boolean,
    val stay: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotLine> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("group", { RotGroup.ADAPTER }, optional = false, nullable = false),
            Field("state", { Str }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("movable", { Bool }, optional = false, nullable = false),
            Field("stay", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotLine(a[0] as String, a[1] as RotGroup, a[2] as String, a[3] as String?, a[4] as Boolean, a[5] as String?) },
            { v -> arrayOf(v.account, v.group, v.state, v.why, v.movable, v.stay) },
        )
    }
}

sealed interface RotLogCause {
    /** 判别格（`k`）那个词。 */
    val k: String

    data object Order : RotLogCause {
        override val k: String get() = "order"
    }
    data object Unusable : RotLogCause {
        override val k: String get() = "unusable"
    }
    data object Temp : RotLogCause {
        override val k: String get() = "temp"
    }
    data object UseNow : RotLogCause {
        override val k: String get() = "useNow"
    }
    @Suppress("UNCHECKED_CAST")
    data class Hold(
        val until: Long? = null,
    ) : RotLogCause, Ordered {
        override val k: String get() = "hold"
        override var wireOrder: IntArray? = null
    }
    data object Error : RotLogCause {
        override val k: String get() = "error"
    }

    companion object {
        val ADAPTER: JsonAdapter<RotLogCause> =
            tagged<RotLogCause>(
                "k",
                listOf(
                Variant("order", RotLogCause.Order::class.java, obj(
                        listOf(
                        Field("k", { tag("order") }, optional = false, nullable = false),
                        ),
                        { RotLogCause.Order },
                        { arrayOf("order") },
                    )),
                Variant("unusable", RotLogCause.Unusable::class.java, obj(
                        listOf(
                        Field("k", { tag("unusable") }, optional = false, nullable = false),
                        ),
                        { RotLogCause.Unusable },
                        { arrayOf("unusable") },
                    )),
                Variant("temp", RotLogCause.Temp::class.java, obj(
                        listOf(
                        Field("k", { tag("temp") }, optional = false, nullable = false),
                        ),
                        { RotLogCause.Temp },
                        { arrayOf("temp") },
                    )),
                Variant("useNow", RotLogCause.UseNow::class.java, obj(
                        listOf(
                        Field("k", { tag("useNow") }, optional = false, nullable = false),
                        ),
                        { RotLogCause.UseNow },
                        { arrayOf("useNow") },
                    )),
                Variant("hold", RotLogCause.Hold::class.java, obj(
                        listOf(
                        Field("k", { tag("hold") }, optional = false, nullable = false),
                        Field("until", { opt(U64) }, optional = true, nullable = true),
                        ),
                        { a -> RotLogCause.Hold(a[1] as Long?) },
                        { v -> arrayOf("hold", v.until) },
                    )),
                Variant("error", RotLogCause.Error::class.java, obj(
                        listOf(
                        Field("k", { tag("error") }, optional = false, nullable = false),
                        ),
                        { RotLogCause.Error },
                        { arrayOf("error") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotLogPage(
    val total: Long,
    val exact: Boolean,
    val next: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotLogPage> = obj(
            listOf(
            Field("total", { U64 }, optional = false, nullable = false),
            Field("exact", { Bool }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            ),
            { a -> RotLogPage(a[0] as Long, a[1] as Boolean, a[2] as Long?) },
            { v -> arrayOf(v.total, v.exact, v.next) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotLogRow(
    val because: String,
    val moved: String,
    val at: Long,
    val from: String,
    val to: String,
    val cause: RotLogCause,
    val why: String? = null,
    val saw: RotSaw? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotLogRow> = obj(
            listOf(
            Field("because", { Str }, optional = false, nullable = false),
            Field("moved", { Str }, optional = false, nullable = false),
            Field("at", { U64 }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("cause", { RotLogCause.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("saw", { opt(RotSaw.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> RotLogRow(a[0] as String, a[1] as String, a[2] as Long, a[3] as String, a[4] as String, a[5] as RotLogCause, a[6] as String?, a[7] as RotSaw?) },
            { v -> arrayOf(v.because, v.moved, v.at, v.from, v.to, v.cause, v.why, v.saw) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotMark(
    val glyph: String? = null,
    val dashed: Boolean,
    val tip: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotMark> = obj(
            listOf(
            Field("glyph", { opt(Str) }, optional = true, nullable = true),
            Field("dashed", { Bool }, optional = false, nullable = false),
            Field("tip", { Str }, optional = false, nullable = false),
            ),
            { a -> RotMark(a[0] as String?, a[1] as Boolean, a[2] as String) },
            { v -> arrayOf(v.glyph, v.dashed, v.tip) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotMate(
    val sid: String,
    val title: String,
    val account: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotMate> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("account", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotMate(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.sid, v.title, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotMeter(
    val key: String,
    val label: String,
    val used: Double,
    val full: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotMeter> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("used", { Dbl }, optional = false, nullable = false),
            Field("full", { Bool }, optional = false, nullable = false),
            ),
            { a -> RotMeter(a[0] as String, a[1] as String, a[2] as Double, a[3] as Boolean) },
            { v -> arrayOf(v.key, v.label, v.used, v.full) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotNote(
    val hint: RotHint,
    val tone: Tone,
    val text: String,
    val detail: String? = null,
    val acts: List<RotHintAct>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotNote> = obj(
            listOf(
            Field("hint", { RotHint.ADAPTER }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = true, nullable = true),
            Field("acts", { opt(arr(RotHintAct.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> RotNote(a[0] as RotHint, a[1] as Tone, a[2] as String, a[3] as String?, a[4] as List<RotHintAct>?) },
            { v -> arrayOf(v.hint, v.tone, v.text, v.detail, v.acts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotOldFile(
    val name: String,
    val path: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotOldFile> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            ),
            { a -> RotOldFile(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.name, v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotPlate(
    val color: Int? = null,
    val label: String,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotPlate> = obj(
            listOf(
            Field("color", { opt(Int32) }, optional = true, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> RotPlate(a[0] as Int?, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.color, v.label, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotPoolRow(
    val account: String,
    val plate: RotPlate,
    val sessions: List<RotMate>,
    val fullAt: String,
    val resetsAt: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotPoolRow> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("plate", { RotPlate.ADAPTER }, optional = false, nullable = false),
            Field("sessions", { arr(RotMate.ADAPTER) }, optional = false, nullable = false),
            Field("fullAt", { Str }, optional = false, nullable = false),
            Field("resetsAt", { Str }, optional = false, nullable = false),
            ),
            { a -> RotPoolRow(a[0] as String, a[1] as RotPlate, a[2] as List<RotMate>, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.account, v.plate, v.sessions, v.fullAt, v.resetsAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotRefused(
    val cells: List<RotBadCell>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotRefused> = obj(
            listOf(
            Field("cells", { arr(RotBadCell.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotRefused(a[0] as List<RotBadCell>) },
            { v -> arrayOf(v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotRemove(
    val enabled: Boolean,
    val why: String? = null,
    val who: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotRemove> = obj(
            listOf(
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("who", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotRemove(a[0] as Boolean, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.enabled, v.why, v.who) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotRow(
    val account: String,
    val row: Long,
    val line: String,
    val hover: String,
    val cells: List<RotCell>,
    val rules: List<String>,
    val marks: List<RotMark>,
    val missing: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotRow> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("row", { Lng }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            Field("hover", { Str }, optional = false, nullable = false),
            Field("cells", { arr(RotCell.ADAPTER) }, optional = false, nullable = false),
            Field("rules", { arr(Str) }, optional = false, nullable = false),
            Field("marks", { arr(RotMark.ADAPTER) }, optional = false, nullable = false),
            Field("missing", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> RotRow(a[0] as String, a[1] as Long, a[2] as String, a[3] as String, a[4] as List<RotCell>, a[5] as List<String>, a[6] as List<RotMark>, a[7] as Boolean?) },
            { v -> arrayOf(v.account, v.row, v.line, v.hover, v.cells, v.rules, v.marks, v.missing) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotSaw(
    val accounts: List<RotSawAcct>,
    val pace: Double? = null,
    val spread: Double? = null,
    val context: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotSaw> = obj(
            listOf(
            Field("accounts", { arr(RotSawAcct.ADAPTER) }, optional = false, nullable = false),
            Field("pace", { opt(Dbl) }, optional = true, nullable = true),
            Field("spread", { opt(Dbl) }, optional = true, nullable = true),
            Field("context", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> RotSaw(a[0] as List<RotSawAcct>, a[1] as Double?, a[2] as Double?, a[3] as Long?) },
            { v -> arrayOf(v.accounts, v.pace, v.spread, v.context) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotSawAcct(
    val id: String,
    val windows: List<RotSawWin>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotSawAcct> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("windows", { arr(RotSawWin.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotSawAcct(a[0] as String, a[1] as List<RotSawWin>) },
            { v -> arrayOf(v.id, v.windows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotSawWin(
    val away: Double? = null,
    val key: String,
    val span: Long,
    val open: Boolean,
    val used: Double,
    val resets: Long? = null,
    val rate: Double? = null,
    val tokensPerPct: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotSawWin> = obj(
            listOf(
            Field("away", { opt(Dbl) }, optional = true, nullable = true),
            Field("key", { Str }, optional = false, nullable = false),
            Field("span", { U64 }, optional = false, nullable = false),
            Field("open", { Bool }, optional = false, nullable = false),
            Field("used", { Dbl }, optional = false, nullable = false),
            Field("resets", { opt(U64) }, optional = true, nullable = true),
            Field("rate", { opt(Dbl) }, optional = true, nullable = true),
            Field("tokensPerPct", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> RotSawWin(a[0] as Double?, a[1] as String, a[2] as Long, a[3] as Boolean, a[4] as Double, a[5] as Long?, a[6] as Double?, a[7] as Long?) },
            { v -> arrayOf(v.away, v.key, v.span, v.open, v.used, v.resets, v.rate, v.tokensPerPct) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotSeat(
    val account: String? = null,
    val why: String? = null,
    val mates: List<RotMate>,
    val hold: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotSeat> = obj(
            listOf(
            Field("account", { opt(Str) }, optional = true, nullable = true),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("mates", { arr(RotMate.ADAPTER) }, optional = false, nullable = false),
            Field("hold", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotSeat(a[0] as String?, a[1] as String?, a[2] as List<RotMate>, a[3] as String?) },
            { v -> arrayOf(v.account, v.why, v.mates, v.hold) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotSeg(
    val from: String,
    val to: String,
    val v: Double,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotSeg> = obj(
            listOf(
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("v", { Dbl }, optional = false, nullable = false),
            ),
            { a -> RotSeg(a[0] as String, a[1] as String, a[2] as Double) },
            { v -> arrayOf(v.from, v.to, v.v) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotStale(
    val rev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotStale> = obj(
            listOf(
            Field("rev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotStale(a[0] as String) },
            { v -> arrayOf(v.rev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotStrategyError(
    val line: Long? = null,
    val msg: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotStrategyError> = obj(
            listOf(
            Field("line", { opt(Lng) }, optional = true, nullable = true),
            Field("msg", { Str }, optional = false, nullable = false),
            ),
            { a -> RotStrategyError(a[0] as Long?, a[1] as String) },
            { v -> arrayOf(v.line, v.msg) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotStrategyId(
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotStrategyId> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> RotStrategyId(a[0] as String) },
            { v -> arrayOf(v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotStrategyItem(
    val id: String,
    val description: String,
    val summary: String,
    val rev: String,
    val error: RotStrategyError? = null,
    val remove: RotRemove,
    val plan: Boolean,
    val tzUnknown: Boolean,
    val hand: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotStrategyItem> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("description", { Str }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            Field("rev", { Str }, optional = false, nullable = false),
            Field("error", { opt(RotStrategyError.ADAPTER) }, optional = true, nullable = true),
            Field("remove", { RotRemove.ADAPTER }, optional = false, nullable = false),
            Field("plan", { Bool }, optional = false, nullable = false),
            Field("tzUnknown", { Bool }, optional = false, nullable = false),
            Field("hand", { Bool }, optional = false, nullable = false),
            ),
            { a -> RotStrategyItem(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as RotStrategyError?, a[5] as RotRemove, a[6] as Boolean, a[7] as Boolean, a[8] as Boolean) },
            { v -> arrayOf(v.id, v.description, v.summary, v.rev, v.error, v.remove, v.plan, v.tzUnknown, v.hand) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotStrategyRev(
    val rev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotStrategyRev> = obj(
            listOf(
            Field("rev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotStrategyRev(a[0] as String) },
            { v -> arrayOf(v.rev) },
        )
    }
}

sealed interface RotTarget {
    data class Sid(
        val value: String,
    ) : RotTarget
    data class Strategy(
        val value: String,
    ) : RotTarget
    data class Pool(
        val value: String?,
    ) : RotTarget

    companion object {
        val ADAPTER: JsonAdapter<RotTarget> =
            external<RotTarget>(
                listOf(
                Ext("sid", RotTarget.Sid::class.java, { Str }, { RotTarget.Sid(it as String) }, { (it as RotTarget.Sid).value }),
                Ext("strategy", RotTarget.Strategy::class.java, { Str }, { RotTarget.Strategy(it as String) }, { (it as RotTarget.Strategy).value }),
                Ext("pool", RotTarget.Pool::class.java, { opt(Str) }, { RotTarget.Pool(it as String?) }, { (it as RotTarget.Pool).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryDecision(
    val pick: String? = null,
    val holdUntil: Long? = null,
    val order: List<String>,
    val why: List<RotTryRow>,
    val fromTemp: Boolean,
    val skipped: List<String>,
    val temp: List<String>,
    val nextNode: Long? = null,
    val strategyError: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryDecision> = obj(
            listOf(
            Field("pick", { opt(Str) }, optional = true, nullable = true),
            Field("holdUntil", { opt(U64) }, optional = true, nullable = true),
            Field("order", { arr(Str) }, optional = false, nullable = false),
            Field("why", { arr(RotTryRow.ADAPTER) }, optional = false, nullable = false),
            Field("fromTemp", { Bool }, optional = false, nullable = false),
            Field("skipped", { arr(Str) }, optional = false, nullable = false),
            Field("temp", { arr(Str) }, optional = false, nullable = false),
            Field("nextNode", { opt(U64) }, optional = true, nullable = true),
            Field("strategyError", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotTryDecision(a[0] as String?, a[1] as Long?, a[2] as List<String>, a[3] as List<RotTryRow>, a[4] as Boolean, a[5] as List<String>, a[6] as List<String>, a[7] as Long?, a[8] as String?) },
            { v -> arrayOf(v.pick, v.holdUntil, v.order, v.why, v.fromTemp, v.skipped, v.temp, v.nextNode, v.strategyError) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryLane(
    val account: String,
    val segs: List<RotTrySeg>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryLane> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("segs", { arr(RotTrySeg.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotTryLane(a[0] as String, a[1] as List<RotTrySeg>) },
            { v -> arrayOf(v.account, v.segs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryRow(
    val account: String,
    val why: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryRow> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            Field("why", { Str }, optional = false, nullable = false),
            ),
            { a -> RotTryRow(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.account, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTrySeg(
    val from: Long,
    val to: Long,
    val sendable: Boolean,
    val reset: Boolean,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTrySeg> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("to", { U64 }, optional = false, nullable = false),
            Field("sendable", { Bool }, optional = false, nullable = false),
            Field("reset", { Bool }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> RotTrySeg(a[0] as Long, a[1] as Long, a[2] as Boolean, a[3] as Boolean, a[4] as String) },
            { v -> arrayOf(v.from, v.to, v.sendable, v.reset, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTrySwitch(
    val at: Long,
    val atText: String,
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTrySwitch> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("atText", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> RotTrySwitch(a[0] as Long, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.at, v.atText, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryTick(
    val at: Long,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryTick> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> RotTryTick(a[0] as Long, a[1] as String) },
            { v -> arrayOf(v.at, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryTimeline(
    val switches: List<RotTrySwitch>,
    val uses: List<RotTryUse>,
    val lanes: List<RotTryLane>,
    val truncated: Boolean,
    val ticks: List<RotTryTick>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryTimeline> = obj(
            listOf(
            Field("switches", { arr(RotTrySwitch.ADAPTER) }, optional = false, nullable = false),
            Field("uses", { arr(RotTryUse.ADAPTER) }, optional = false, nullable = false),
            Field("lanes", { arr(RotTryLane.ADAPTER) }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("ticks", { arr(RotTryTick.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotTryTimeline(a[0] as List<RotTrySwitch>, a[1] as List<RotTryUse>, a[2] as List<RotTryLane>, a[3] as Boolean, a[4] as List<RotTryTick>) },
            { v -> arrayOf(v.switches, v.uses, v.lanes, v.truncated, v.ticks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotTryUse(
    val from: Long,
    val to: Long,
    val account: String? = null,
    val fromTemp: Boolean,
    val skipped: List<String>,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotTryUse> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("to", { U64 }, optional = false, nullable = false),
            Field("account", { opt(Str) }, optional = true, nullable = true),
            Field("fromTemp", { Bool }, optional = false, nullable = false),
            Field("skipped", { arr(Str) }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> RotTryUse(a[0] as Long, a[1] as Long, a[2] as String?, a[3] as Boolean, a[4] as List<String>, a[5] as String) },
            { v -> arrayOf(v.from, v.to, v.account, v.fromTemp, v.skipped, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationFactsReply(
    val now: Long,
    val accounts: List<Fact>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationFactsReply> = obj(
            listOf(
            Field("now", { U64 }, optional = false, nullable = false),
            Field("accounts", { arr(Fact.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RotationFactsReply(a[0] as Long, a[1] as List<Fact>) },
            { v -> arrayOf(v.now, v.accounts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationFactsReq(
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationFactsReq> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotationFactsReq(a[0] as String?) },
            { v -> arrayOf(v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationJoinReq(
    val sid: String,
    val pool: RotJoin?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationJoinReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("pool", { opt(RotJoin.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> RotationJoinReq(a[0] as String, a[1] as RotJoin?) },
            { v -> arrayOf(v.sid, v.pool) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationPlanReq(
    val strategy: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationPlanReq> = obj(
            listOf(
            Field("strategy", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> RotationPlanReq(a[0] as String?) },
            { v -> arrayOf(v.strategy) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationSettingsReq(
    val strategy: String,
    val edit: RotEdit,
    val ifRev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationSettingsReq> = obj(
            listOf(
            Field("strategy", { Str }, optional = false, nullable = false),
            Field("edit", { RotEdit.ADAPTER }, optional = false, nullable = false),
            Field("ifRev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationSettingsReq(a[0] as String, a[1] as RotEdit, a[2] as String) },
            { v -> arrayOf(v.strategy, v.edit, v.ifRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategiesReply(
    val strategies: List<RotStrategyItem>,
    val plan: String,
    val oldScripts: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategiesReply> = obj(
            listOf(
            Field("strategies", { arr(RotStrategyItem.ADAPTER) }, optional = false, nullable = false),
            Field("plan", { Str }, optional = false, nullable = false),
            Field("oldScripts", { Lng }, optional = false, nullable = false),
            ),
            { a -> RotationStrategiesReply(a[0] as List<RotStrategyItem>, a[1] as String, a[2] as Long) },
            { v -> arrayOf(v.strategies, v.plan, v.oldScripts) },
        )
    }
}

data object RotationStrategiesReq {
    val ADAPTER: JsonAdapter<RotationStrategiesReq> = obj(emptyList(), { RotationStrategiesReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyAddReq(
    val source: String? = null,
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyAddReq> = obj(
            listOf(
            Field("source", { opt(Str) }, optional = true, nullable = true),
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyAddReq(a[0] as String?, a[1] as String) },
            { v -> arrayOf(v.source, v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyCopyReq(
    val id: String,
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyCopyReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyCopyReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyDeleteReq(
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyDeleteReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyDeleteReq(a[0] as String) },
            { v -> arrayOf(v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyRenameReq(
    val id: String,
    val name: String,
    val ifRev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyRenameReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("ifRev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyRenameReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.id, v.name, v.ifRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyRewriteReq(
    val id: String,
    val ifRev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyRewriteReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("ifRev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyRewriteReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.ifRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationStrategyTzReq(
    val id: String,
    val tz: String,
    val ifRev: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationStrategyTzReq> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("tz", { Str }, optional = false, nullable = false),
            Field("ifRev", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationStrategyTzReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.id, v.tz, v.ifRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationTempReply(
    val temp: List<String>,
    val off: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationTempReply> = obj(
            listOf(
            Field("temp", { arr(Str) }, optional = false, nullable = false),
            Field("off", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> RotationTempReply(a[0] as List<String>, a[1] as List<String>) },
            { v -> arrayOf(v.temp, v.off) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationTempReq(
    val sid: String,
    val op: Raw,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationTempReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("op", { RawJson }, optional = false, nullable = false),
            ),
            { a -> RotationTempReq(a[0] as String, a[1] as Raw) },
            { v -> arrayOf(v.sid, v.op) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationTryReply(
    val now: Long,
    val description: String,
    val source: String? = null,
    val useNowRefused: Long? = null,
    val decision: RotTryDecision,
    val timeline: RotTryTimeline,
    val pool: List<RotPoolRow>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationTryReply> = obj(
            listOf(
            Field("now", { U64 }, optional = false, nullable = false),
            Field("description", { Str }, optional = false, nullable = false),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            Field("useNowRefused", { opt(Lng) }, optional = true, nullable = true),
            Field("decision", { RotTryDecision.ADAPTER }, optional = false, nullable = false),
            Field("timeline", { RotTryTimeline.ADAPTER }, optional = false, nullable = false),
            Field("pool", { opt(arr(RotPoolRow.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> RotationTryReply(a[0] as Long, a[1] as String, a[2] as String?, a[3] as Long?, a[4] as RotTryDecision, a[5] as RotTryTimeline, a[6] as List<RotPoolRow>?) },
            { v -> arrayOf(v.now, v.description, v.source, v.useNowRefused, v.decision, v.timeline, v.pool) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationTryReq(
    val source: String,
    val settings: Raw? = null,
    val start: String? = null,
    val current: String? = null,
    val temp: List<String>,
    val hours: Int? = null,
    val useNow: String? = null,
    val agent: String? = null,
    val pool: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationTryReq> = obj(
            listOf(
            Field("source", { Str }, optional = false, nullable = false),
            Field("settings", { opt(RawJson) }, optional = true, nullable = true),
            Field("start", { opt(Str) }, optional = true, nullable = true),
            Field("current", { opt(Str) }, optional = true, nullable = true),
            Field("temp", { arr(Str) }, optional = false, nullable = false),
            Field("hours", { opt(Int32) }, optional = true, nullable = true),
            Field("useNow", { opt(Str) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("pool", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RotationTryReq(a[0] as String, a[1] as Raw?, a[2] as String?, a[3] as String?, a[4] as List<String>, a[5] as Int?, a[6] as String?, a[7] as String?, a[8] as String?) },
            { v -> arrayOf(v.source, v.settings, v.start, v.current, v.temp, v.hours, v.useNow, v.agent, v.pool) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationUseNowReq(
    val sid: String,
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationUseNowReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> RotationUseNowReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.sid, v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationViewReply(
    val now: Long,
    val nowText: String,
    val title: String?,
    val strategy: RotStrategyItem?,
    val board: RotBoard,
    val start: String,
    val current: String,
    val lineup: List<RotLine>,
    val manual: Boolean,
    val off: List<String>,
    val accounts: List<RotAccount>,
    val listed: Long,
    val decision: RotTryDecision?,
    val timeline: RotTryTimeline? = null,
    val log: List<RotLogRow>,
    val logPage: RotLogPage? = null,
    val hints: List<RotNote>,
    val can: RotCan? = null,
    val foot: String? = null,
    val seat: RotSeat? = null,
    val join: RotJoinRow? = null,
    val pool: List<RotPoolRow>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationViewReply> = obj(
            listOf(
            Field("now", { U64 }, optional = false, nullable = false),
            Field("nowText", { Str }, optional = false, nullable = false),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            Field("strategy", { opt(RotStrategyItem.ADAPTER) }, optional = false, nullable = true),
            Field("board", { RotBoard.ADAPTER }, optional = false, nullable = false),
            Field("start", { Str }, optional = false, nullable = false),
            Field("current", { Str }, optional = false, nullable = false),
            Field("lineup", { arr(RotLine.ADAPTER) }, optional = false, nullable = false),
            Field("manual", { Bool }, optional = false, nullable = false),
            Field("off", { arr(Str) }, optional = false, nullable = false),
            Field("accounts", { arr(RotAccount.ADAPTER) }, optional = false, nullable = false),
            Field("listed", { Lng }, optional = false, nullable = false),
            Field("decision", { opt(RotTryDecision.ADAPTER) }, optional = false, nullable = true),
            Field("timeline", { opt(RotTryTimeline.ADAPTER) }, optional = true, nullable = true),
            Field("log", { arr(RotLogRow.ADAPTER) }, optional = false, nullable = false),
            Field("logPage", { opt(RotLogPage.ADAPTER) }, optional = true, nullable = true),
            Field("hints", { arr(RotNote.ADAPTER) }, optional = false, nullable = false),
            Field("can", { opt(RotCan.ADAPTER) }, optional = true, nullable = true),
            Field("foot", { opt(Str) }, optional = true, nullable = true),
            Field("seat", { opt(RotSeat.ADAPTER) }, optional = true, nullable = true),
            Field("join", { opt(RotJoinRow.ADAPTER) }, optional = true, nullable = true),
            Field("pool", { opt(arr(RotPoolRow.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> RotationViewReply(a[0] as Long, a[1] as String, a[2] as String?, a[3] as RotStrategyItem?, a[4] as RotBoard, a[5] as String, a[6] as String, a[7] as List<RotLine>, a[8] as Boolean, a[9] as List<String>, a[10] as List<RotAccount>, a[11] as Long, a[12] as RotTryDecision?, a[13] as RotTryTimeline?, a[14] as List<RotLogRow>, a[15] as RotLogPage?, a[16] as List<RotNote>, a[17] as RotCan?, a[18] as String?, a[19] as RotSeat?, a[20] as RotJoinRow?, a[21] as List<RotPoolRow>?) },
            { v -> arrayOf(v.now, v.nowText, v.title, v.strategy, v.board, v.start, v.current, v.lineup, v.manual, v.off, v.accounts, v.listed, v.decision, v.timeline, v.log, v.logPage, v.hints, v.can, v.foot, v.seat, v.join, v.pool) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotationViewReq(
    val target: RotTarget,
    val hours: Int? = null,
    val limit: Long? = null,
    val sawChanged: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotationViewReq> = obj(
            listOf(
            Field("target", { RotTarget.ADAPTER }, optional = false, nullable = false),
            Field("hours", { opt(Int32) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("sawChanged", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> RotationViewReq(a[0] as RotTarget, a[1] as Int?, a[2] as Long?, a[3] as Boolean?) },
            { v -> arrayOf(v.target, v.hours, v.limit, v.sawChanged) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAccountOf(
    val sid: String,
    val product: SessionAccountReply,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAccountOf> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("product", { SessionAccountReply.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionAccountOf(a[0] as String, a[1] as SessionAccountReply) },
            { v -> arrayOf(v.sid, v.product) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAccountReply(
    val account: String?,
    val name: String,
    val `when`: SessionAccountReplyWhen,
    val from: String?,
    val accountLine: String?,
    val fromLine: String?,
    val usage: Usage?,
    val stale: Boolean,
    val hover: List<List<QuotaCell>>,
    val sampled: String?,
    val differs: Boolean,
    val badge: SessionAccountReplyBadge?,
    val ownUpstream: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAccountReply> = obj(
            listOf(
            Field("account", { opt(Str) }, optional = false, nullable = true),
            Field("name", { Str }, optional = false, nullable = false),
            Field("when", { SessionAccountReplyWhen.ADAPTER }, optional = false, nullable = false),
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("accountLine", { opt(Str) }, optional = false, nullable = true),
            Field("fromLine", { opt(Str) }, optional = false, nullable = true),
            Field("usage", { opt(Usage.ADAPTER) }, optional = false, nullable = true),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("hover", { arr(arr(QuotaCell.ADAPTER)) }, optional = false, nullable = false),
            Field("sampled", { opt(Str) }, optional = false, nullable = true),
            Field("differs", { Bool }, optional = false, nullable = false),
            Field("badge", { opt(SessionAccountReplyBadge.ADAPTER) }, optional = false, nullable = true),
            Field("ownUpstream", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionAccountReply(a[0] as String?, a[1] as String, a[2] as SessionAccountReplyWhen, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as Usage?, a[7] as Boolean, a[8] as List<List<QuotaCell>>, a[9] as String?, a[10] as Boolean, a[11] as SessionAccountReplyBadge?, a[12] as String?) },
            { v -> arrayOf(v.account, v.name, v.`when`, v.from, v.accountLine, v.fromLine, v.usage, v.stale, v.hover, v.sampled, v.differs, v.badge, v.ownUpstream) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAccountReq(
    val sids: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAccountReq> = obj(
            listOf(
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> SessionAccountReq(a[0] as List<String>) },
            { v -> arrayOf(v.sids) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAccounts(
    val accounts: List<SessionAccountOf>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAccounts> = obj(
            listOf(
            Field("accounts", { arr(SessionAccountOf.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionAccounts(a[0] as List<SessionAccountOf>) },
            { v -> arrayOf(v.accounts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Usage(
    val slot: String? = null,
    val window: String? = null,
    val value: String,
    val reset: String? = null,
    val text: String,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Usage> = obj(
            listOf(
            Field("slot", { opt(Str) }, optional = true, nullable = true),
            Field("window", { opt(Str) }, optional = true, nullable = true),
            Field("value", { Str }, optional = false, nullable = false),
            Field("reset", { opt(Str) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Usage(a[0] as String?, a[1] as String?, a[2] as String, a[3] as String?, a[4] as String, a[5] as Tone) },
            { v -> arrayOf(v.slot, v.window, v.value, v.reset, v.text, v.tone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class VerifyCheck(
    val level: CheckLevel,
    val account: String?,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<VerifyCheck> = obj(
            listOf(
            Field("level", { CheckLevel.ADAPTER }, optional = false, nullable = false),
            Field("account", { opt(Str) }, optional = false, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> VerifyCheck(a[0] as CheckLevel, a[1] as String?, a[2] as String) },
            { v -> arrayOf(v.level, v.account, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class VerifyReport(
    val pass: Boolean,
    val fails: Int,
    val checks: List<VerifyCheck>,
    val total: Int,
    val headline: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<VerifyReport> = obj(
            listOf(
            Field("pass", { Bool }, optional = false, nullable = false),
            Field("fails", { Int32 }, optional = false, nullable = false),
            Field("checks", { arr(VerifyCheck.ADAPTER) }, optional = false, nullable = false),
            Field("total", { Int32 }, optional = false, nullable = false),
            Field("headline", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> VerifyReport(a[0] as Boolean, a[1] as Int, a[2] as List<VerifyCheck>, a[3] as Int, a[4] as String?) },
            { v -> arrayOf(v.pass, v.fails, v.checks, v.total, v.headline) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WarmFailed(
    val at: Long,
    val why: String,
    val raw: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WarmFailed> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("why", { Str }, optional = false, nullable = false),
            Field("raw", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> WarmFailed(a[0] as Long, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.at, v.why, v.raw) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Warmed(
    val agent: String,
    val account: String,
    val sent: Boolean,
    val at: Long,
    val resetsAt: Long?,
    val failed: WarmFailed?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Warmed> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("sent", { Bool }, optional = false, nullable = false),
            Field("at", { U64 }, optional = false, nullable = false),
            Field("resets_at", { opt(U64) }, optional = false, nullable = true),
            Field("failed", { opt(WarmFailed.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> Warmed(a[0] as String, a[1] as String, a[2] as Boolean, a[3] as Long, a[4] as Long?, a[5] as WarmFailed?) },
            { v -> arrayOf(v.agent, v.account, v.sent, v.at, v.resetsAt, v.failed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WinFact(
    val key: String,
    val span: Long,
    val open: Boolean,
    val used: Double,
    val resets: Long? = null,
    val rate: Double? = null,
    val tokensPerPct: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WinFact> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("span", { U64 }, optional = false, nullable = false),
            Field("open", { Bool }, optional = false, nullable = false),
            Field("used", { Dbl }, optional = false, nullable = false),
            Field("resets", { opt(U64) }, optional = true, nullable = true),
            Field("rate", { opt(Dbl) }, optional = true, nullable = true),
            Field("tokensPerPct", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> WinFact(a[0] as String, a[1] as Long, a[2] as Boolean, a[3] as Double, a[4] as Long?, a[5] as Double?, a[6] as Long?) },
            { v -> arrayOf(v.key, v.span, v.open, v.used, v.resets, v.rate, v.tokensPerPct) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WindowShow(
    val name: String,
    val key: String? = null,
    val pct: Int? = null,
    val resetsAt: Long? = null,
    val from: QuotaSource,
    val tokensPerPct: Long? = null,
    val perPctText: String? = null,
    val tone: Tone,
    val row: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WindowShow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("key", { opt(Str) }, optional = true, nullable = true),
            Field("pct", { opt(Int32) }, optional = true, nullable = true),
            Field("resetsAt", { opt(U64) }, optional = true, nullable = true),
            Field("from", { QuotaSource.ADAPTER }, optional = false, nullable = false),
            Field("tokensPerPct", { opt(U64) }, optional = true, nullable = true),
            Field("perPctText", { opt(Str) }, optional = true, nullable = true),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("row", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> WindowShow(a[0] as String, a[1] as String?, a[2] as Int?, a[3] as Long?, a[4] as QuotaSource, a[5] as Long?, a[6] as String?, a[7] as Tone, a[8] as Int?) },
            { v -> arrayOf(v.name, v.key, v.pct, v.resetsAt, v.from, v.tokensPerPct, v.perPctText, v.tone, v.row) },
        )
    }
}
