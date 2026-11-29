# Dotwork: notes

The engine's design, the decisions behind it, and the app's behaviour.

## The engine as it is now

- `packages/particle-engine/README.md` lists the engine's current docs. Start there.
- [Consistency](particle-consistency.md): the twelve rules and the plan that the engine is being made to follow.
- [The blueprint](particle-blueprint.md): the engine as built (a test holds the code to it).
- [The blocks](particle-blocks.md) and [their API](particle-blocks-api.md): the little language a scene is written in.
- [The ledger](particle-ledger.md): decisions about the engine, in the words they were made in.
- The design notes `particle-*.md`: each one a piece of the engine, its plan and its reasoning.

## The apps

- [Architecture](architecture.md): how the code is organized and how the parts talk to each other.
- [Particle pictures: markers](particles.md): how pictures attach to the text and what the AI is given.
- [Acceptance](acceptance.md): what the Studio and Reader must do, as behaviour that can be checked.
- [Hosting](hosting.md): putting it on the web, and the Studio's password.

## Earlier

- [The first engine's design](engine.md), [its format](engine-format.md), [behaviours](engine-behaviours.md),
  how it grew ([1](engine-history.md), [2](engine-history-2.md), [3](engine-history-3.md), [4](engine-history-4.md)),
  and the outside [reviews](reviews/).
- [The particle studio](particle-studio.md): the editor's design, with mockups in `playground/mockups/`.
