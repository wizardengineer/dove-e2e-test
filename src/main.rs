//! Terminal setup, title screen and the main loop.

use std::io::{self, Write};

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{KeyCode, KeyModifiers};
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};
use crossterm::terminal::{
    self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{execute, queue};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use rust_roguelike::core::{MAP_H, MAP_W};
use rust_roguelike::game::Game;
use rust_roguelike::input;
use rust_roguelike::render::Renderer;
use rust_roguelike::save;

fn main() {
    install_panic_hook();
    if let Err(err) = run_in_terminal() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

/// Restores the terminal if the game panics while it owns the screen.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
        default_hook(panic_info);
    }));
}

fn run_in_terminal() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, Hide)?;

    let result = run(&mut out);

    // Always restore the terminal, even when the game loop failed.
    let cleanup = execute!(out, Show, LeaveAlternateScreen);
    terminal::disable_raw_mode()?;
    result?;
    cleanup?;
    Ok(())
}

fn run(out: &mut impl Write) -> io::Result<()> {
    let Some(mut game) = title_screen(out)? else {
        return Ok(());
    };

    let (mut cols, mut rows) =
        terminal::size().unwrap_or((MAP_W as u16 + 2, MAP_H as u16 + 7));
    let mut renderer = Renderer::new(cols, rows);

    loop {
        if let Ok((new_cols, new_rows)) = terminal::size() {
            if new_cols != cols || new_rows != rows {
                cols = new_cols;
                rows = new_rows;
                renderer.resize(cols, rows);
                execute!(out, Clear(ClearType::All))?;
            }
        }

        renderer.render(out, &game)?;

        let command = input::read_command()?;
        if !game.handle(command) {
            break;
        }
    }

    Ok(())
}

fn title_screen(out: &mut impl Write) -> io::Result<Option<Game>> {
    let has_save = save::exists();
    draw_title(out, has_save, None)?;

    loop {
        let (code, modifiers) = input::read_key()?;
        if modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(None);
        }
        match code {
            KeyCode::Char('n') | KeyCode::Char('N') => {
                return Ok(Some(Game::new(ChaCha8Rng::from_entropy())));
            }
            KeyCode::Char('c') | KeyCode::Char('C') if has_save => match save::load() {
                Ok(Some(game)) => return Ok(Some(game)),
                Ok(None) => draw_title(out, has_save, Some("No saved game found."))?,
                Err(err) => draw_title(
                    out,
                    has_save,
                    Some(&format!("Could not load the save: {err}")),
                )?,
            },
            KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return Ok(None),
            _ => {}
        }
    }
}

fn draw_title(out: &mut impl Write, has_save: bool, notice: Option<&str>) -> io::Result<()> {
    execute!(out, Clear(ClearType::All))?;
    queue!(
        out,
        MoveTo(2, 1),
        SetForegroundColor(Color::Yellow),
        Print("D U N G E O N   C R A W L"),
        ResetColor
    )?;
    queue!(out, MoveTo(2, 3), Print("A tiny terminal roguelike."))?;

    let mut row = 5;
    if has_save {
        queue!(out, MoveTo(2, row), Print("C  continue saved game"))?;
        row += 1;
    }
    queue!(out, MoveTo(2, row), Print("N  new game"))?;
    queue!(out, MoveTo(2, row + 1), Print("Q  quit"))?;

    if let Some(text) = notice {
        queue!(
            out,
            MoveTo(2, row + 3),
            SetForegroundColor(Color::Red),
            Print(text),
            ResetColor
        )?;
    }
    out.flush()
}
