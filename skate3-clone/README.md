# SKATE³ — a park session

A Skate 3 style skateboarding game that runs in the browser, built with
[three.js](https://threejs.org/) and Vite. Ride a concrete skatepark with a
quarter pipe, a bowl, banks and rails; flick the mouse for flip tricks; grind,
manual and chain everything into a combo before the 120-second session ends.

## Run it

```bash
npm install
npm run dev
```

Open the URL Vite prints (usually http://localhost:5173) and hit **START SESSION**.

```bash
npm run build     # production build in dist/
npm run preview   # serve the production build
```

## Controls

| Input | Action |
| --- | --- |
| `W` / `↑` | Push |
| `S` / `↓` | Brake |
| `A` `D` / `←` `→` | Steer |
| `Space` | Ollie |
| `R` | Respawn |
| Right mouse — flick `↑` | Ollie |
| Right mouse — flick `↓` | Pop shove-it |
| Right mouse — flick `←` / `→` | Kickflip / Heelflip |
| Right mouse — flick `↖` / `↗` | Varial kickflip / Hardflip |
| Right mouse — flick `↙` / `↘` | 360 flip / Laser flip |
| Fast flick `←` / `→` | Double kickflip / Double heelflip |
| Right mouse — hold `↑` / `↓` | Nose manual / Manual |
| `M` (hold) | Manual |
| Left mouse (in air) | Grab |
| Near a rail (ollie onto it) | Auto-grind (balance with `A`/`D`) |

Chain tricks without bailing to grow the multiplier. Grinds and manuals pay
out per second. Bail and the live combo is gone; land it and the points bank.

## Tech notes

- `src/main.js` — renderer, game loop, session wiring.
- `src/core/` — event bus, input, config.
- `src/world/park.js` — analytic skatepark: geometry, heightfield, rails,
  collision blocks, lights and sky.
- `src/skater/` — player physics on the heightfield, flick-it trick system,
  grind/manual logic, skater rig and chase camera.
- `src/ui/` — scoring/session logic and the DOM HUD.

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: a team: lead, Park, Skater and Hud workers, and a reviewer (three.js).

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a Skate 3 style skateboarding game clone that runs in the browser with three.js: a skatepark with ramps, rails and a bowl, a third-person skater with push, ollie, kickflip, grind and manual, a flick-it style trick control on the mouse, a combo score, and a session timer. Use the team: split it across workers (world, skater physics and tricks, UI and scoring) and have a reviewer check it. npm run dev must start it.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
