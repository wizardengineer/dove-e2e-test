//! Keyboard input.

use std::io;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use crate::core::{Command, Dir};

/// Blocks until a key is pressed and returns it with its modifiers.
/// Non-key terminal events (resize, mouse) are skipped.
pub fn read_key() -> io::Result<(KeyCode, KeyModifiers)> {
    loop {
        if let Event::Key(key) = event::read()? {
            if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
                return Ok((key.code, key.modifiers));
            }
        }
    }
}

/// Maps a key press to a game command. Pure, so it is easy to test.
pub fn command_for_key(code: KeyCode, modifiers: KeyModifiers) -> Command {
    if code == KeyCode::Char('c') && modifiers.contains(KeyModifiers::CONTROL) {
        return Command::Quit;
    }

    match code {
        KeyCode::Char('h') | KeyCode::Left => Command::Move(Dir::W),
        KeyCode::Char('j') | KeyCode::Down => Command::Move(Dir::S),
        KeyCode::Char('k') | KeyCode::Up => Command::Move(Dir::N),
        KeyCode::Char('l') | KeyCode::Right => Command::Move(Dir::E),
        KeyCode::Char('y') => Command::Move(Dir::NW),
        KeyCode::Char('u') => Command::Move(Dir::NE),
        KeyCode::Char('b') => Command::Move(Dir::SW),
        KeyCode::Char('n') => Command::Move(Dir::SE),
        KeyCode::Char('.') | KeyCode::Char(' ') => Command::Wait,
        KeyCode::Char('g') => Command::Pickup,
        KeyCode::Char('>') => Command::Descend,
        KeyCode::Char('i') => Command::ToggleInventory,
        KeyCode::Char(digit @ '1'..='9') => Command::Use(digit as u8 - b'0'),
        KeyCode::Char('S') => Command::Save,
        KeyCode::Char('s') if modifiers.contains(KeyModifiers::SHIFT) => Command::Save,
        KeyCode::Char('?') => Command::Help,
        KeyCode::Esc => Command::Cancel,
        KeyCode::Char('Q') => Command::Quit,
        _ => Command::Unknown,
    }
}

/// Blocks until the next command.
pub fn read_command() -> io::Result<Command> {
    let (code, modifiers) = read_key()?;
    Ok(command_for_key(code, modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(code: KeyCode) -> Command {
        command_for_key(code, KeyModifiers::NONE)
    }

    #[test]
    fn vim_keys_move() {
        assert_eq!(plain(KeyCode::Char('h')), Command::Move(Dir::W));
        assert_eq!(plain(KeyCode::Char('j')), Command::Move(Dir::S));
        assert_eq!(plain(KeyCode::Char('k')), Command::Move(Dir::N));
        assert_eq!(plain(KeyCode::Char('l')), Command::Move(Dir::E));
        assert_eq!(plain(KeyCode::Char('y')), Command::Move(Dir::NW));
        assert_eq!(plain(KeyCode::Char('u')), Command::Move(Dir::NE));
        assert_eq!(plain(KeyCode::Char('b')), Command::Move(Dir::SW));
        assert_eq!(plain(KeyCode::Char('n')), Command::Move(Dir::SE));
    }

    #[test]
    fn arrow_keys_move() {
        assert_eq!(plain(KeyCode::Left), Command::Move(Dir::W));
        assert_eq!(plain(KeyCode::Down), Command::Move(Dir::S));
        assert_eq!(plain(KeyCode::Up), Command::Move(Dir::N));
        assert_eq!(plain(KeyCode::Right), Command::Move(Dir::E));
    }

    #[test]
    fn waiting_keys_wait() {
        assert_eq!(plain(KeyCode::Char('.')), Command::Wait);
        assert_eq!(plain(KeyCode::Char(' ')), Command::Wait);
    }

    #[test]
    fn action_keys_map() {
        assert_eq!(plain(KeyCode::Char('g')), Command::Pickup);
        assert_eq!(plain(KeyCode::Char('>')), Command::Descend);
        assert_eq!(plain(KeyCode::Char('i')), Command::ToggleInventory);
        assert_eq!(plain(KeyCode::Char('?')), Command::Help);
    }

    #[test]
    fn digits_use_inventory_slots() {
        for digit in '1'..='9' {
            let number = digit as u8 - b'0';
            assert_eq!(plain(KeyCode::Char(digit)), Command::Use(number));
        }
        assert_eq!(plain(KeyCode::Char('0')), Command::Unknown);
    }

    #[test]
    fn shift_s_saves() {
        assert_eq!(
            command_for_key(KeyCode::Char('S'), KeyModifiers::SHIFT),
            Command::Save
        );
        assert_eq!(
            command_for_key(KeyCode::Char('s'), KeyModifiers::SHIFT),
            Command::Save
        );
        assert_eq!(plain(KeyCode::Char('s')), Command::Unknown);
    }

    #[test]
    fn quits_and_cancels() {
        assert_eq!(plain(KeyCode::Char('Q')), Command::Quit);
        assert_eq!(
            command_for_key(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Command::Quit
        );
        assert_eq!(plain(KeyCode::Esc), Command::Cancel);
    }

    #[test]
    fn unmapped_keys_are_unknown() {
        assert_eq!(plain(KeyCode::Char('z')), Command::Unknown);
        assert_eq!(plain(KeyCode::F(1)), Command::Unknown);
        assert_eq!(plain(KeyCode::Tab), Command::Unknown);
    }
}
