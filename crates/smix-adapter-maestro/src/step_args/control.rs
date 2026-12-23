use std::fmt;

use crate::*;

/// The variables a block is given, by name: a value can be a secret.
fn names(env: &[(String, String)]) -> Vec<&str> {
    env.iter().map(|(name, _)| name.as_str()).collect()
}

/// Arguments for [`Step::RunFlowConditional`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RunFlowConditionalArgs {
    /// Raw path string from the yaml (relative to invoking file).
    pub file: String,
    /// Precondition. `None` runs unconditionally.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<FlowCondition>,
    /// Outputs alias: after the subflow runs, read the device
    /// pasteboard (canonical "what the subflow captured via
    /// copyTextFrom") and write it into the parent flow's output map
    /// under this name. None ⇒ no capture. Mirrors maestro yaml
    /// `runFlow: { file, as: <name> }` capture form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_name: Option<String>,
    /// Variables visible to the subflow only, in yaml order. Values
    /// are expanded against the caller's scope on entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    /// `label` / `optional`.
    #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
    pub opts: BlockOptions,
}

/// `env` is said by its names.
impl fmt::Debug for RunFlowConditionalArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let RunFlowConditionalArgs {
            file,
            when,
            as_name,
            env,
            opts,
        } = self;
        f.debug_struct("RunFlowConditionalArgs")
            .field("file", file)
            .field("when", when)
            .field("as_name", as_name)
            .field("env", &names(env))
            .field("opts", opts)
            .finish()
    }
}

/// Arguments for [`Step::RunFlowInline`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RunFlowInlineArgs {
    /// Precondition. `None` runs unconditionally.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<FlowCondition>,
    /// Inline step list. Runtime executes top-to-bottom under the
    /// same warning channel as the parent flow.
    pub steps: Vec<Step>,
    /// Variables visible to the body only; see
    /// [`RunFlowConditionalArgs::env`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    /// `label` / `optional`.
    #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
    pub opts: BlockOptions,
}

/// `env` is said by its names.
impl fmt::Debug for RunFlowInlineArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let RunFlowInlineArgs {
            when,
            steps,
            env,
            opts,
        } = self;
        f.debug_struct("RunFlowInlineArgs")
            .field("when", when)
            .field("steps", steps)
            .field("env", &names(env))
            .field("opts", opts)
            .finish()
    }
}

/// Arguments for [`Step::Repeat`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RepeatArgs {
    /// How many iterations at most. `None` means only the condition
    /// decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<u32>,
    /// What must hold to run another iteration. `None` means only
    /// the count decides. The string form (`while: "<expr>"`) is a
    /// smix extension and lives in `while_expr` below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_: Option<Box<FlowCondition>>,
    /// The smix-only expression form of `while`, when that is what
    /// was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_expr: Option<String>,
    /// Body to run per iteration (recursively parsed).
    pub commands: Vec<Step>,
    /// `label` / `optional`.
    #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
    pub opts: BlockOptions,
}

/// Arguments for [`Step::Retry`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetryArgs {
    /// Extra retry attempts on top of initial run.
    pub max_retries: u32,
    /// Body to attempt (recursively parsed).
    pub commands: Vec<Step>,
}

/// Arguments for [`Step::RunScript`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RunScriptArgs {
    /// Raw script source (inline literal or file path verbatim).
    pub source: String,
    /// `when:` — maestro's `YamlRunScript` carries one, and smix
    /// refused the whole mapping form until 10.2, so there was no
    /// way to write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Box<FlowCondition>>,
    /// `env:` — parsed and carried. There is no JS runtime behind
    /// this verb, so nothing reads these yet; dropping them at the
    /// parser would be the silent swallow C4 closed everywhere else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    /// `label` / `optional`.
    #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
    pub opts: BlockOptions,
}

/// `env` is said by its names.
impl fmt::Debug for RunScriptArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let RunScriptArgs {
            source,
            when,
            env,
            opts,
        } = self;
        f.debug_struct("RunScriptArgs")
            .field("source", source)
            .field("when", when)
            .field("env", &names(env))
            .field("opts", opts)
            .finish()
    }
}

/// Arguments for [`Step::EvalScript`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvalScriptArgs {
    /// Raw expression source.
    pub source: String,
}

/// Arguments for [`Step::Fixture`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FixtureArgs {
    /// Fixture id (looked up in the registry).
    pub id: String,
    /// Optional yaml-side timeout override (in ms). None → uses
    /// the registry's declared `timeoutMs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}
