use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::agent_runtime::{AgentRunner, report_preflight_error};
use crate::config::{self, Config};
use crate::memory::{MemoryStore, format_list};
use crate::openai::SdkOpenAi;
use crate::paths::RuntimePaths;
use crate::policy::RunMode;
use crate::prompt::{InputBackend, InteractiveApproval, PromptOptions};
use crate::socket_client::{Notifier, SocketClient};

#[derive(Debug, Parser)]
#[command(
    name = "roamer",
    version,
    about = "Roamer desktop companion and Rust agent runtime"
)]
struct RootCli {
    #[command(subcommand)]
    command: Option<RootCommand>,
}

#[derive(Debug, Subcommand)]
enum RootCommand {
    /// Start the X11 renderer in the background.
    Daemon,
    /// Stop the renderer daemon.
    Stop,
    /// Prompt for a question and run the agent in a separate process.
    Ask(AskArgs),
    /// Run one agent query directly.
    Agent(AgentArgs),
    /// Send a command to the renderer Unix socket.
    Ctl(CtlArgs),
    /// Inspect configuration or manage the OpenAI credential.
    Config(ConfigArgs),
    /// Inspect or maintain long-term memory.
    Memory(MemoryArgs),
    /// Discover local skills.
    Skills(SkillsArgs),
    /// Inspect configured stdio MCP servers.
    Mcp(McpArgs),
    /// Inspect lightweight Rust run traces.
    Traces(TracesArgs),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum ModeArg {
    Chat,
    Assist,
    Act,
}
impl From<ModeArg> for RunMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Chat => Self::Chat,
            ModeArg::Assist => Self::Assist,
            ModeArg::Act => Self::Act,
        }
    }
}

#[derive(Debug, Args)]
struct AskArgs {
    #[arg(long, value_enum)]
    backend: Option<InputBackend>,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
    #[arg(long)]
    choose_mode: bool,
    #[arg(value_name = "PROMPT", trailing_var_arg = true)]
    prompt: Vec<String>,
}

#[derive(Debug, Args)]
struct AgentArgs {
    #[arg(long)]
    query: String,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
}

#[derive(Debug, Args)]
struct CtlArgs {
    #[arg(long)]
    socket: Option<PathBuf>,
    #[arg(long, default_value_t = 2.0)]
    timeout: f64,
    #[command(subcommand)]
    command: CtlCommand,
}

#[derive(Debug, Subcommand)]
enum CtlCommand {
    State {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(crate::socket_client::VALID_STATES))]
        name: String,
    },
    Text {
        message: String,
    },
    Music {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=1))]
        status: u8,
    },
    Emote {
        name: String,
        #[arg(long, default_value_t = 0.0)]
        seconds: f64,
    },
    Emotes,
}

#[derive(Debug, Args)]
struct ConfigArgs {
    #[command(subcommand)]
    command: ConfigCommand,
}
#[derive(Debug, Subcommand)]
enum ConfigCommand {
    Show,
    SetKey {
        key: Option<String>,
        #[arg(long)]
        stdin: bool,
    },
    ClearKey,
}

#[derive(Debug, Args)]
struct MemoryArgs {
    #[command(subcommand)]
    command: MemoryCommand,
}
#[derive(Debug, Subcommand)]
enum MemoryCommand {
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        include_deleted: bool,
    },
    Forget {
        id: i64,
    },
    Reindex {
        #[arg(long)]
        batch_size: Option<usize>,
    },
}

#[derive(Debug, Args)]
struct SkillsArgs {
    #[command(subcommand)]
    command: SkillsCommand,
}
#[derive(Debug, Subcommand)]
enum SkillsCommand {
    List,
}

#[derive(Debug, Args)]
struct McpArgs {
    #[command(subcommand)]
    command: McpCommand,
}
#[derive(Debug, Subcommand)]
enum McpCommand {
    List { server: Option<String> },
}

#[derive(Debug, Args)]
struct TracesArgs {
    #[command(subcommand)]
    command: TracesCommand,
}
#[derive(Debug, Subcommand)]
enum TracesCommand {
    Recent {
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

pub async fn run<I, T>(args: I) -> Result<()>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let normalized = normalize_argv(args);
    let cli = match RootCli::try_parse_from(normalized) {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            error.print()?;
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    let paths = RuntimePaths::discover();
    match cli.command {
        None => crate::renderer::run(false),
        Some(RootCommand::Daemon) => crate::renderer::run(true),
        Some(RootCommand::Stop) => crate::renderer::stop(),
        Some(RootCommand::Ask(args)) => run_ask(&paths, args).await,
        Some(RootCommand::Agent(args)) => run_agent(&paths, args).await,
        Some(RootCommand::Ctl(args)) => run_ctl(&paths, args),
        Some(RootCommand::Config(args)) => run_config(&paths, args),
        Some(RootCommand::Memory(args)) => run_memory(&paths, args).await,
        Some(RootCommand::Skills(args)) => run_skills(&paths, args),
        Some(RootCommand::Mcp(args)) => run_mcp(&paths, args).await,
        Some(RootCommand::Traces(args)) => run_traces(&paths, args),
    }
}

pub fn normalize_argv<I, T>(args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let mut args = args.into_iter().map(Into::into).collect::<Vec<_>>();
    if args.is_empty() {
        args.push(OsString::from("roamer"));
    }
    let executable = PathBuf::from(&args[0]);
    let name = executable
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("roamer");
    let alias = match name {
        "roamer-ask" => Some("ask"),
        "roamer-agent" => Some("agent"),
        "roamerctl" => Some("ctl"),
        _ => None,
    };
    if let Some(command) = alias {
        args.insert(1, OsString::from(command));
    }
    if alias.is_none()
        && args
            .get(1)
            .and_then(|value| value.to_str())
            .is_some_and(|value| matches!(value, "--daemon" | "-d"))
    {
        args[1] = OsString::from("daemon");
    }
    if alias.is_none()
        && args
            .get(1)
            .and_then(|value| value.to_str())
            .is_some_and(|value| matches!(value, "--stop" | "-s"))
    {
        args[1] = OsString::from("stop");
    }
    args
}

async fn run_ask(paths: &RuntimePaths, args: AskArgs) -> Result<()> {
    let config = config::load(paths)?;
    let backend = args.backend.unwrap_or_else(env_backend);
    let initial_mode = args
        .mode
        .map(Into::into)
        .unwrap_or_else(|| env_mode(&config));
    let answer = if args.prompt.is_empty() {
        crate::prompt::collect(&PromptOptions {
            backend,
            choose_mode: args.choose_mode,
            initial_mode,
            placeholder: "ask roamer".to_string(),
            password: false,
        })?
    } else {
        Some(crate::prompt::PromptAnswer {
            text: args.prompt.join(" "),
            mode: initial_mode,
        })
    };
    let Some(mut answer) = answer else {
        return Ok(());
    };
    if let Some(local) = parse_slash_command(&answer.text)? {
        match local {
            SlashCommand::Query { mode, query } => {
                answer.mode = mode;
                answer.text = query;
            }
            command => {
                let output = execute_slash(paths, &config, command).await?;
                println!("{output}");
                SocketClient::new(paths)
                    .text_and_state(&crate::display::markdown_to_display_text(&output), "done");
                return Ok(());
            }
        }
    }
    query_with_config(paths, config, &answer.text, answer.mode, backend).await
}

async fn run_agent(paths: &RuntimePaths, args: AgentArgs) -> Result<()> {
    let config = config::load(paths)?;
    let mode = args
        .mode
        .map(Into::into)
        .unwrap_or_else(|| env_mode(&config));
    query_with_config(paths, config, &args.query, mode, InputBackend::Cli).await
}

async fn query_with_config(
    paths: &RuntimePaths,
    config: Config,
    query: &str,
    mode: RunMode,
    backend: InputBackend,
) -> Result<()> {
    let notifier: Arc<dyn Notifier> = Arc::new(SocketClient::new(paths));
    let api_key = match require_api_key(paths, backend) {
        Ok(key) => key,
        Err(error) => {
            report_preflight_error(
                notifier.as_ref(),
                &format!("OpenAI credentials are required: {error:#}"),
            );
            return Err(error);
        }
    };
    let transport = Arc::new(SdkOpenAi::new(
        api_key,
        Duration::from_secs(config.request_timeout_seconds),
    )?);
    let approvals = Arc::new(InteractiveApproval { backend });
    let runner = AgentRunner::new(paths.clone(), config, transport, notifier, approvals);
    runner.run(query, mode).await.map(|_| ())
}

fn require_api_key(paths: &RuntimePaths, backend: InputBackend) -> Result<String> {
    if let Some(key) = config::api_key(paths)? {
        return Ok(key);
    }
    eprintln!("OpenAI API key not found. It will be saved in credentials.json with mode 0600.");
    let Some(key) = crate::prompt::collect_secret(backend, "OpenAI API key")? else {
        return Err(anyhow!("credential entry was cancelled"));
    };
    config::store_api_key(paths, &key)?;
    Ok(key)
}

fn run_ctl(paths: &RuntimePaths, args: CtlArgs) -> Result<()> {
    let client = args
        .socket
        .map(SocketClient::with_path)
        .unwrap_or_else(|| SocketClient::new(paths))
        .with_timeout(Duration::from_secs_f64(args.timeout.max(0.1)));
    match args.command {
        CtlCommand::State { name } => client.state(&name),
        CtlCommand::Text { message } => client.text(&message),
        CtlCommand::Music { status } => client.music(status == 1),
        CtlCommand::Emote { name, seconds } => {
            client.emote(&name, (seconds > 0.0).then_some((seconds * 20.0) as u32))
        }
        CtlCommand::Emotes => {
            let directory = std::env::var_os("ROAMER_PETS_DIR")
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
                .or_else(|| {
                    let path = paths.home.join("assets/pets");
                    path.is_dir().then_some(path)
                })
                .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/pets"));
            for name in crate::socket_client::list_emotes(&directory)? {
                println!("{name}");
            }
            Ok(())
        }
    }
}

fn run_config(paths: &RuntimePaths, args: ConfigArgs) -> Result<()> {
    match args.command {
        ConfigCommand::Show => println!("{}", serde_json::to_string_pretty(&config::load(paths)?)?),
        ConfigCommand::SetKey { key, stdin } => {
            let key = if let Some(key) = key {
                key
            } else if stdin || !io::stdin().is_terminal() {
                let mut key = String::new();
                io::stdin().read_to_string(&mut key)?;
                key
            } else {
                crate::prompt::collect_secret(InputBackend::Cli, "OpenAI API key")?
                    .ok_or_else(|| anyhow!("credential entry was cancelled"))?
            };
            config::store_api_key(paths, &key)?;
            println!("Stored OpenAI API key in {}.", paths.credentials.display());
        }
        ConfigCommand::ClearKey => {
            config::clear_api_key(paths)?;
            println!("Cleared stored OpenAI API key.");
        }
    }
    Ok(())
}

async fn run_memory(paths: &RuntimePaths, args: MemoryArgs) -> Result<()> {
    let store = MemoryStore::new(paths);
    match args.command {
        MemoryCommand::List {
            limit,
            include_deleted,
        } => println!("{}", format_list(&store.list(limit, include_deleted)?)),
        MemoryCommand::Forget { id } => println!(
            "{}",
            if store.forget(id)? {
                format!("Forgot memory {id}.")
            } else {
                format!("No active memory found with id {id}.")
            }
        ),
        MemoryCommand::Reindex { batch_size } => {
            let config = config::load(paths)?;
            let api_key = require_api_key(paths, InputBackend::Cli)?;
            let count = store
                .reindex(
                    &SdkOpenAi::new(api_key, Duration::from_secs(config.request_timeout_seconds))?,
                    &config.embedding_model,
                    config.embedding_dimensions,
                    batch_size.unwrap_or(config.memory_reindex_batch_size),
                )
                .await?;
            println!("Reindexed {count} memory embedding(s).");
        }
    }
    Ok(())
}

fn run_skills(paths: &RuntimePaths, args: SkillsArgs) -> Result<()> {
    let config = config::load(paths)?;
    match args.command {
        SkillsCommand::List => println!(
            "{}",
            crate::skills::format_list(&crate::skills::discover(paths, &config)?)
        ),
    }
    Ok(())
}

async fn run_mcp(paths: &RuntimePaths, args: McpArgs) -> Result<()> {
    let config = config::load(paths)?;
    match args.command {
        McpCommand::List { server } => {
            println!("{}", crate::mcp::list(&config, server.as_deref()).await?)
        }
    }
    Ok(())
}

fn run_traces(paths: &RuntimePaths, args: TracesArgs) -> Result<()> {
    let config = config::load(paths)?;
    match args.command {
        TracesCommand::Recent { limit } => {
            println!("{}", crate::trace::recent(paths, &config, limit)?)
        }
    }
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
enum SlashCommand {
    Query { mode: RunMode, query: String },
    Memory,
    Forget(i64),
    Skills,
    Mcp(Option<String>),
    Note(String),
    Context,
    ClearContext,
    Traces,
    Help,
}

fn parse_slash_command(value: &str) -> Result<Option<SlashCommand>> {
    let value = value.trim();
    if !value.starts_with('/') {
        return Ok(None);
    }
    let (command, rest) = value
        .split_once(char::is_whitespace)
        .map(|(left, right)| (left, right.trim()))
        .unwrap_or((value, ""));
    let query = |mode| {
        if rest.is_empty() {
            Err(anyhow!("{command} requires a query"))
        } else {
            Ok(Some(SlashCommand::Query {
                mode,
                query: rest.to_string(),
            }))
        }
    };
    match command {
        "/chat" => query(RunMode::Chat),
        "/assist" => query(RunMode::Assist),
        "/act" => query(RunMode::Act),
        "/mode" => {
            let (mode, query_text) = rest
                .split_once(char::is_whitespace)
                .ok_or_else(|| anyhow!("/mode requires MODE and QUERY"))?;
            if !matches!(mode, "chat" | "assist" | "act") {
                return Err(anyhow!("unknown mode: {mode}"));
            }
            if query_text.trim().is_empty() {
                return Err(anyhow!("/mode requires a query"));
            }
            Ok(Some(SlashCommand::Query {
                mode: RunMode::parse(mode),
                query: query_text.trim().to_string(),
            }))
        }
        "/memory" => Ok(Some(SlashCommand::Memory)),
        "/forget" => Ok(Some(SlashCommand::Forget(
            rest.parse()
                .context("/forget requires a numeric memory id")?,
        ))),
        "/skills" => Ok(Some(SlashCommand::Skills)),
        "/mcp" => Ok(Some(SlashCommand::Mcp(
            (!rest.is_empty()).then(|| rest.to_string()),
        ))),
        "/note" => {
            if rest.is_empty() {
                Err(anyhow!("/note requires text"))
            } else {
                Ok(Some(SlashCommand::Note(rest.to_string())))
            }
        }
        "/context" => Ok(Some(SlashCommand::Context)),
        "/clear-context" => Ok(Some(SlashCommand::ClearContext)),
        "/traces" => Ok(Some(SlashCommand::Traces)),
        "/help" => Ok(Some(SlashCommand::Help)),
        _ => Err(anyhow!("unknown slash command: {command}; use /help")),
    }
}

async fn execute_slash(
    paths: &RuntimePaths,
    config: &Config,
    command: SlashCommand,
) -> Result<String> {
    match command {
        SlashCommand::Memory => Ok(format_list(&MemoryStore::new(paths).list(20, false)?)),
        SlashCommand::Forget(id) => Ok(if MemoryStore::new(paths).forget(id)? {
            format!("Forgot memory {id}.")
        } else {
            format!("No active memory found with id {id}.")
        }),
        SlashCommand::Skills => Ok(crate::skills::format_list(&crate::skills::discover(
            paths, config,
        )?)),
        SlashCommand::Mcp(server) => crate::mcp::list(config, server.as_deref()).await,
        SlashCommand::Note(note) => Ok(crate::context::add_note(paths, &note, "slash")?
            .map(|id| format!("Added context note {id}."))
            .unwrap_or_else(|| "No context note added.".to_string())),
        SlashCommand::Context => crate::context::format(paths),
        SlashCommand::ClearContext => {
            let (notes, summaries) = crate::context::clear(paths)?;
            Ok(format!(
                "Cleared {notes} note(s) and {summaries} summary entry/entries."
            ))
        }
        SlashCommand::Traces => crate::trace::recent(paths, config, 10),
        SlashCommand::Help => Ok(SLASH_HELP.to_string()),
        SlashCommand::Query { .. } => unreachable!(),
    }
}

const SLASH_HELP: &str = "Roamer slash commands:\n/chat QUERY\n/assist QUERY\n/act QUERY\n/mode MODE QUERY\n/memory\n/forget ID\n/skills\n/mcp [SERVER]\n/note TEXT\n/context\n/clear-context\n/traces\n/help";

fn env_backend() -> InputBackend {
    match std::env::var("ROAMER_INPUT_BACKEND")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "x11" | "gtk" | "qt" => InputBackend::X11,
        "cli" => InputBackend::Cli,
        _ => InputBackend::Auto,
    }
}

fn env_mode(config: &Config) -> RunMode {
    std::env::var("ROAMER_RUN_MODE")
        .ok()
        .map(|value| RunMode::parse(&value))
        .unwrap_or_else(|| RunMode::parse(&config.default_run_mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_all_argv_zero_aliases_and_legacy_daemon_flags() {
        assert_eq!(
            normalize_argv(["/bin/roamer-ask", "hello"]),
            vec!["/bin/roamer-ask", "ask", "hello"]
        );
        assert_eq!(
            normalize_argv(["roamer-agent", "--query", "hi"]),
            vec!["roamer-agent", "agent", "--query", "hi"]
        );
        assert_eq!(
            normalize_argv(["roamerctl", "state", "idle"]),
            vec!["roamerctl", "ctl", "state", "idle"]
        );
        assert_eq!(
            normalize_argv(["roamer", "--daemon"]),
            vec!["roamer", "daemon"]
        );
        assert_eq!(normalize_argv(["roamer", "-s"]), vec!["roamer", "stop"]);
    }

    #[test]
    fn parses_preserved_slash_commands_and_mode_directives() {
        assert_eq!(
            parse_slash_command("/chat hello").unwrap(),
            Some(SlashCommand::Query {
                mode: RunMode::Chat,
                query: "hello".into()
            })
        );
        assert_eq!(
            parse_slash_command("/forget 12").unwrap(),
            Some(SlashCommand::Forget(12))
        );
        assert_eq!(
            parse_slash_command("/clear-context").unwrap(),
            Some(SlashCommand::ClearContext)
        );
        assert!(parse_slash_command("/goal obsolete").is_err());
    }

    #[test]
    fn local_command_parsing_does_not_touch_api_credentials() {
        for args in [
            vec!["roamer", "config", "show"],
            vec!["roamer", "memory", "list"],
            vec!["roamer", "skills", "list"],
            vec!["roamer", "mcp", "list"],
            vec!["roamer", "traces", "recent"],
        ] {
            assert!(RootCli::try_parse_from(args).is_ok());
        }
    }
}
