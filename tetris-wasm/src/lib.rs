//! Tetris, in Rust, on a canvas.
//!
//! The crate owns the whole game: rules, timing, input and drawing. The page
//! only loads the module and provides a `<canvas id="game">`.

mod board;
mod game;
mod piece;
mod render;
mod rng;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, KeyboardEvent};

use crate::game::Game;
use crate::render::Renderer;

/// Runs once the WebAssembly module is instantiated.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("no document"))?;
    let canvas = document
        .get_element_by_id("game")
        .ok_or_else(|| JsValue::from_str("missing <canvas id=\"game\">"))?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| JsValue::from_str("#game is not a canvas"))?;

    let renderer = Rc::new(Renderer::new(&canvas)?);
    let game = Rc::new(RefCell::new(Game::new(random_seed())));

    let keydown = {
        let game = Rc::clone(&game);
        Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
            let code = event.code();
            if is_game_key(&code) {
                event.prevent_default();
            }
            if event.repeat() {
                return;
            }
            game.borrow_mut().key_down(&code);
        })
    };
    window.add_event_listener_with_callback("keydown", keydown.as_ref().unchecked_ref())?;

    let keyup = {
        let game = Rc::clone(&game);
        Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
            game.borrow_mut().key_up(&event.code());
        })
    };
    window.add_event_listener_with_callback("keyup", keyup.as_ref().unchecked_ref())?;

    let blur = {
        let game = Rc::clone(&game);
        Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            game.borrow_mut().clear_input();
        })
    };
    window.add_event_listener_with_callback("blur", blur.as_ref().unchecked_ref())?;

    let frame: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let frame_handle = Rc::clone(&frame);
    let last = Rc::new(Cell::new(now_ms(&window)));
    let window_for_frame = window.clone();
    let renderer_for_frame = Rc::clone(&renderer);
    let game_for_frame = Rc::clone(&game);

    *frame.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        let now = now_ms(&window_for_frame);
        let dt = ((now - last.get()) / 1000.0).clamp(0.0, 0.1);
        last.set(now);

        {
            let mut game = game_for_frame.borrow_mut();
            game.update(dt);
            if let Err(error) = renderer_for_frame.draw(&game) {
                web_sys::console::error_1(&error);
            }
        }

        if let Some(callback) = frame_handle.borrow().as_ref() {
            let _ = window_for_frame.request_animation_frame(callback.as_ref().unchecked_ref());
        }
    }));

    if let Some(callback) = frame.borrow().as_ref() {
        window.request_animation_frame(callback.as_ref().unchecked_ref())?;
    }

    // The page lives for the whole session, so the listeners and the frame
    // closure stay alive by leaking them.
    std::mem::forget(keydown);
    std::mem::forget(keyup);
    std::mem::forget(blur);
    std::mem::forget(frame);
    Ok(())
}

fn now_ms(window: &web_sys::Window) -> f64 {
    window
        .performance()
        .map(|performance| performance.now())
        .unwrap_or(0.0)
}

fn random_seed() -> u64 {
    let time = js_sys::Date::now() as u64;
    let noise = (js_sys::Math::random() * 1_000_000.0) as u64;
    time ^ noise.rotate_left(17) ^ 1
}

fn is_game_key(code: &str) -> bool {
    matches!(
        code,
        "ArrowLeft"
            | "ArrowRight"
            | "ArrowUp"
            | "ArrowDown"
            | "Space"
            | "KeyA"
            | "KeyD"
            | "KeyW"
            | "KeyS"
            | "KeyZ"
            | "KeyX"
            | "KeyC"
            | "KeyP"
            | "Escape"
            | "Enter"
    )
}
