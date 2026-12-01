use std::{ffi::OsString, path::PathBuf};

use clap::{Args, Parser, Subcommand};

use crate::backend::BackendKind;

#[derive(Parser)]
#[command(name = "hazel", version, about = "A Wayland compositor you write in Lua", arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Start the compositor, logging to the terminal")]
    Run(RunOptions),
    #[command(about = "Start the compositor as a login session, logging to $XDG_STATE_HOME/hazel/hazel.log")]
    Session(RunOptions),
    #[command(about = "Run a Lua chunk in the running Hazel and print what it returns")]
    Eval {
        #[command(flatten)]
        display: DisplayOption,
        #[arg(value_name = "LUA", help = "The chunk to run; read from stdin when left out")]
        chunk: Option<String>,
    },
    #[command(about = "Type Lua chunks into the running Hazel, one per line")]
    Repl {
        #[command(flatten)]
        display: DisplayOption,
    },
    #[command(about = "Reload the running Hazel's config, as wm:reload() does")]
    Reload {
        #[command(flatten)]
        display: DisplayOption,
    },
    #[command(about = "Print when the running Hazel last loaded its config, and the Lua errors it shows now in full")]
    Errors {
        #[command(flatten)]
        display: DisplayOption,
    },
    #[command(about = "Stop the running Hazel, as wm:quit() does")]
    Quit {
        #[command(flatten)]
        display: DisplayOption,
    },
    #[command(about = "Print which main.lua Hazel would load, and every folder it looked in")]
    Config,
    #[command(about = "Print LuaLS type definitions for the whole Lua API")]
    Typedefs,
}

#[derive(Args)]
pub struct RunOptions {
    #[arg(long, value_name = "DIR", env = "HAZEL_COMPOSITOR_DIR", help = "Load main.lua from DIR instead of ~/.config/hazel")]
    pub config: Option<PathBuf>,
    #[arg(long, value_enum, help = "tty when started outside a Wayland session, nested inside one")]
    pub backend: Option<BackendKind>,
}

#[derive(Args)]
pub struct DisplayOption {
    #[arg(long = "display", value_name = "NAME", env = "WAYLAND_DISPLAY", help = "The Wayland display of the Hazel to talk to")]
    pub name: Option<OsString>,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("hazel").chain(args.iter().copied()))
    }

    #[test]
    fn the_command_definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn bare_hazel_shows_the_help_instead_of_starting() {
        let error = parse(&[]).err().unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand);
    }

    #[test]
    fn run_takes_a_config_dir_and_a_backend() {
        let Command::Run(options) = parse(&["run", "--config", "/tmp/cfg", "--backend", "nested"]).unwrap().command else {
            panic!("not run");
        };
        assert_eq!(options.config, Some(PathBuf::from("/tmp/cfg")));
        assert_eq!(options.backend, Some(BackendKind::Nested));
    }

    #[test]
    fn unknown_commands_and_backends_are_errors() {
        assert_eq!(parse(&["start"]).err().unwrap().kind(), clap::error::ErrorKind::InvalidSubcommand);
        assert_eq!(parse(&["run", "--backend", "x11"]).err().unwrap().kind(), clap::error::ErrorKind::InvalidValue);
        assert_eq!(parse(&["--dump-typedefs"]).err().unwrap().kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[test]
    fn eval_takes_the_display_and_an_optional_chunk() {
        let Command::Eval { display, chunk } = parse(&["eval", "--display", "wayland-3", "return 1"]).unwrap().command else {
            panic!("not eval");
        };
        assert_eq!(display.name, Some(OsString::from("wayland-3")));
        assert_eq!(chunk.as_deref(), Some("return 1"));
    }
}
