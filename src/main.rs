mod app;
mod capture;
mod modes;
mod mouse;
mod renderer;

use std::error::Error;

use clap::{Parser, Subcommand};
use winit::event_loop::EventLoop;

use app::App;
use modes::ZoomMode;

/// Zoomer — Linux CLI screen magnifier.
/// Zooms the screen in-place using a fullscreen overlay.
#[derive(Parser)]
#[command(name = "zoomer", version, about)]
struct Cli {
    /// Enable live screen capture for video playback
    #[arg(long, global = true)]
    live: bool,

    #[command(subcommand)]
    command: Command,
}

fn parse_color(s: &str) -> Result<u32, String> {
    let s = s.trim_start_matches('#');
    u32::from_str_radix(s, 16).map_err(|e| format!("Invalid hex color: {}", e))
}

#[derive(Subcommand)]
enum Command {
    /// Zoom the entire screen. Mouse movement pans the zoomed view.
    Screen {
        /// Initial zoom level (1.0 = no zoom, 2.0 = 2x, etc.)
        #[arg(short, long, default_value_t = 2.0)]
        zoom: f32,

        /// Optional radius for circular lens mode (omit for full-screen zoom).
        #[arg(short, long)]
        radius: Option<u32>,

        /// Optional border color for circular lens mode in hex (e.g. FF0000).
        #[arg(short, long, value_parser = parse_color)]
        color: Option<u32>,

        /// Darken the background outside the magnifying lens.
        #[arg(long, default_value_t = false)]
        overlay: bool,
    },

    /// Circular magnifying lens that follows the mouse cursor.
    Cursor {
        /// Radius of the magnifying lens in pixels.
        #[arg(short, long, default_value_t = 150)]
        radius: u32,

        /// Magnification level inside the lens.
        #[arg(short, long, default_value_t = 2.0)]
        zoom: f32,

        /// Optional border color for circular lens mode in hex (e.g. FF0000).
        #[arg(short, long, value_parser = parse_color)]
        color: Option<u32>,

        /// Darken the background outside the magnifying lens.
        #[arg(long, default_value_t = false)]
        overlay: bool,
    },

    /// Circular magnifying lens at fixed screen coordinates.
    Region {
        /// X coordinate of the lens center.
        #[arg(long)]
        x: i32,

        /// Y coordinate of the lens center.
        #[arg(long)]
        y: i32,

        /// Radius of the magnifying lens in pixels.
        #[arg(short, long, default_value_t = 150)]
        radius: u32,

        /// Magnification level inside the lens.
        #[arg(short, long, default_value_t = 2.0)]
        zoom: f32,

        /// Optional border color for circular lens mode in hex (e.g. FF0000).
        #[arg(short, long, value_parser = parse_color)]
        color: Option<u32>,

        /// Darken the background outside the magnifying lens.
        #[arg(long, default_value_t = false)]
        overlay: bool,
    },

    /// Full-screen zoom with spotlight around cursor. Outside dims with zoom.
    Focus {
        /// Base radius of the spotlight circle in pixels.
        #[arg(short, long, default_value_t = 200)]
        radius: u32,

        /// Minimum radius of the spotlight circle in pixels.
        #[arg(long, default_value_t = 50)]
        min_radius: u32,

        /// Maximum radius of the spotlight circle in pixels.
        #[arg(long, default_value_t = 800)]
        max_radius: u32,

        /// Initial zoom level (1.0 = no zoom).
        #[arg(short, long, default_value_t = 2.0)]
        zoom: f32,

        /// Optional border color for the spotlight circle in hex (e.g. FF0000).
        #[arg(short, long, value_parser = parse_color)]
        color: Option<u32>,
    },

    /// Full-screen zoom with drag-to-pan momentum physics.
    Pan {
        /// Initial zoom level (1.0 = no zoom).
        #[arg(short, long, default_value_t = 2.0)]
        zoom: f32,
    },
}

fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();

    let mode = match cli.command {
        Command::Screen {
            zoom,
            radius,
            color,
            overlay,
        } => ZoomMode::Screen {
            zoom,
            radius,
            border_color: color,
            overlay,
        },
        Command::Cursor {
            radius,
            zoom,
            color,
            overlay,
        } => ZoomMode::Cursor {
            radius,
            zoom,
            border_color: color,
            overlay,
        },
        Command::Region {
            x,
            y,
            radius,
            zoom,
            color,
            overlay,
        } => ZoomMode::Region {
            x,
            y,
            radius,
            zoom,
            border_color: color,
            overlay,
        },
        Command::Focus {
            radius,
            min_radius,
            max_radius,
            zoom,
            color,
        } => ZoomMode::Focus {
            zoom,
            base_radius: radius,
            min_radius,
            max_radius,
            border_color: color,
        },
        Command::Pan { zoom } => ZoomMode::Pan { zoom },
    };

    let event_loop = EventLoop::new()?;
    let mut app = App::new(mode, cli.live);
    event_loop.run_app(&mut app)?;
    Ok(())
}
// agy --conversation=ab2e7cc9-4a98-4cca-abef-104a7e07c37b
