# GPUI for React developers

Notes from building Tweakwing, for someone who knows React and TypeScript well. Everything here refers to **GPUI 0.3.0**, the version we pin; the `main` branch differs. Statements about internals were checked in the 0.3.0 source, and the redraw rules also with a render-counting test.

The document grows with the code. [Not used yet](#not-used-yet) lists what we have no example for.

## The model in one page

| React | GPUI | Main difference |
|---|---|---|
| Component instance with state | `Entity<T>` where `T: Render` | You own the handle; it does not live in the tree |
| Function component with props | `RenderOnce` struct | Consumed by rendering, no hooks |
| `setState` | Mutate, then `cx.notify()` | Nothing is detected for you |
| Zustand or Redux store | `Entity<T>` without `Render` | Same mechanism as a view |
| Context | `Global` | One value per app, not per subtree |
| Virtual DOM and reconciliation | None | Elements are rebuilt, painted and dropped |
| `memo` | `.cached(style)` | Opt-in, and needs a known size |
| `useEffect` cleanup | Dropping a `Subscription` or `Task` | Ownership is the cleanup |
| DOM and CSS | `div()` and Taffy | Flexbox and grid, but no cascade beyond text styles |

One frame:

```
event -> update entity -> notify -> effects flushed -> window dirty
      -> render -> request_layout -> prepaint -> paint -> GPU
```

## State

### `Entity<T>`

**What and why.** A reference-counted handle to a value owned by the `App`. Several views can share one value without `Rc<RefCell<T>>`. `HardwareStore` is a plain entity; `Shell`, `Overview` and `Battery` are entities that also implement `Render`.

**Inside.** The value sits in a map inside `App`. The handle holds an ID and a reference count. Access always needs a context:

```rust
self.store.read(cx).snapshot();                         // shared borrow of cx
handle.update(cx, |store, cx| store.submit(command, cx)); // exclusive access
```

During `update` the value is taken out of the map and put back afterwards. Reading or updating the same entity in between panics.

**React.** Like a store you pass by reference. The entity survives when its view is not shown: `Shell` keeps `overview` and `battery` alive while only one is on screen, so switching screens loses no state. React would unmount the hidden one.

**Ownership.** Cloning a handle is cheap and shares the value. The value is dropped with the last strong handle. `read` borrows `cx`, so you cannot call `update` while holding the result. Either finish with the borrow or clone what you need, as `limit_control` in `views/battery.rs` does with the supported levels.

**Mistakes.** Updating an entity from inside its own `update`: use the `&mut self` you already have. Two entities holding strong handles to each other: they never drop.

### `WeakEntity<T>`

**What and why.** A handle that does not keep the value alive. It breaks cycles and lets async work notice that its owner is gone.

**Inside.** Every access tries to upgrade first, so `update` returns a `Result`.

```rust
// store.rs: the task is stored in the entity it updates
cx.spawn(async move |this, cx| {
    while let Some(update) = updates.next().await {
        if this.update(cx, |store, cx| store.apply(update, cx)).is_err() {
            return; // the store is gone
        }
    }
})
```

With a strong handle here, the store would own the task and the task would own the store.

**Rule of thumb.** Strong handles point from parent to child or from view to store. Everything pointing back is weak. `cx.listener` and `cx.observe` already use weak handles for you.

**Element closures** are dropped after the frame that replaces them, so a strong clone there is not a permanent leak. `views/battery.rs` clones the store handle into `on_select` for that reason.

### `Context<T>`, `App` and `Window`

**What.** `App` is all global state. `Context<T>` is `App` plus "which entity am I", and dereferences to `App`. `Window` is separate: focus, size, input.

**Why.** There are no hidden globals or hook order. What a function can do is visible in its parameters:

| Parameter | Can |
|---|---|
| `&App` | Read entities and globals |
| `&mut App` | Also update entities |
| `&mut Context<T>` | Also `notify`, `spawn`, `observe`, `listener` for `T` |
| `&mut Window` | Focus, size, drawing |
| `&mut AsyncApp` | Same access across `await`, through closures |

**Lifetimes.** Contexts are borrowed, never stored. To use one later, take the context the callback gives you.

**`use<>` in return types.** In edition 2024, `-> impl IntoElement` is assumed to borrow every argument, including `cx`. This would block the next use of `cx`:

```rust
fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<>
```

`use<>` states that the element borrows nothing, so `Shell::render` can build the sidebar, then the header.

## Views and elements

### `Render`

**What.** Turns an entity's state into elements. It takes `&mut self`, but treat it as pure: derive values, do not change state.

**React.** The render function of a component, without hooks. There is no dependency tracking to configure and no stale closure from an earlier render, because state is read from the entity when the handler runs.

**Performance.** Render may run on every frame of an animation or resize. We compute labels and percentages here (`present.rs`), which is cheap, and never do I/O.

### `RenderOnce` and `IntoElement`

**What.** `RenderOnce` is for components without state: `Button`, `Badge`, `SettingRow` in `components.rs`. `IntoElement` is "can become an element", roughly `ReactNode`. `#[derive(IntoElement)]` connects them.

**Ownership.** `render(self, ...)` consumes the struct, so fields move into elements without cloning. Children of different types are stored as `AnyElement`, as in `SettingRow::control`.

**React.** Optional props become builder methods:

```rust
Button::new("Retry").disabled(!store.can_submit()).on_click(...)
```

**When to use which.** Start with `RenderOnce`. Use an entity only when something must survive between frames and has no better owner. None of our components needed one.

**Mistake.** Storing elements in a struct to reuse them. They are valid for one frame; store the data instead.

### `Element`

**What.** The low-level trait behind `div`, `svg` and text. It has three phases, with typed state passed between them:

1. `request_layout`: give Taffy a style and children
2. `prepaint`: bounds are known; register hitboxes
3. `paint`: draw and attach input handlers

**Consequence.** Handlers exist only after an element was painted. In tests, a frame must be drawn before the UI reacts to a changed tree; see `Ui::settle` in `views/tests.rs`.

### Stateful elements

**What.** `div()` becomes `Stateful<Div>` when given `.id(...)`. Clicks, scrolling, `active` styles and accessibility roles need this.

**Inside.** GPUI keeps state such as scroll offset between frames, keyed by the **path** of IDs from the root. An element that is not drawn loses its state.

**React.** Similar to `key`, but the ID is the only identity. There is no position-based fallback.

**Our use.** The scroll container in `Shell` has the screen title as its ID, so each screen gets its own scroll state. Segments use `("segment", index)` inside a parent that has its own ID.

**Mistake.** The same ID twice under one parent: both elements share state. `Button` uses its label as ID, so two equal labels under the same parent would clash.

## Change and redraw

### Invalidation

This is where React intuition fails most. Rules for 0.3.0:

1. `cx.notify()` marks the entity as changed. Changing a field without it shows nothing.
2. GPUI records which entities were **read while drawing**. A `notify` from any of them makes the window dirty.
3. A dirty window calls `render` on **every visible view**, not only the changed one.
4. A view embedded with `.cached(style)` is skipped, unless it or a view inside it was notified, or its bounds, clipping, text style or opacity changed.
5. Several notifications before a frame give one frame. No notification means no frame.

Measured with a root view and three children, counting `render` calls:

| Action | Root | Reads the model | Unrelated | Cached, reads the model |
|---|---|---|---|---|
| First frame | 1 | 1 | 1 | 1 |
| Model not read by anyone notifies | 1 | 1 | 1 | 1 |
| Model notifies | 2 | 2 | 2 | **1, now stale** |
| Cached view notifies itself | 3 | 3 | 3 | 2 |

The third row is a trap: caching a view that reads a model without observing it freezes the view.

**Our approach.** No caching. Rendering a screen is cheap, and frames only happen on real changes. The effective optimisation is to notify less: `HardwareStore::apply` ignores old snapshots, and the simulator sends nothing while visible values are unchanged (PERF-010).

**What we got wrong.** `Shell` first kept a copy of `connected` and observed the store "to re-render only when the connection changes". By rule 3 that saved nothing. Now it reads the store in `render`, and rule 2 does the rest.

### Observers

**What.** `cx.observe(&entity, callback)` runs after that entity notifies.

```rust
// views/battery.rs
let observe_store = cx.observe(&store, |_, _, cx| cx.notify());
```

**Why keep it,** if reading during render is enough? It is the convention, and it makes the view safe to cache later. An observer is required when something other than drawing must happen.

**Inside.** Callbacks are queued as effects and run when the outermost `update` ends, not inside `notify`. So an observer sees the final state, and several notifications of one entity can collapse into one call. Do not use observers to count changes.

### Subscriptions and events

**What.** `observe`, `subscribe`, `on_focus_lost` and `observe_window_visibility` all return a `Subscription`. Dropping it unregisters the callback.

**React.** The cleanup function of `useEffect`, called automatically by ownership.

```rust
_subscriptions: [visibility, focus_lost],   // views/shell.rs
```

**Mistakes.** `let _ = cx.observe(...)` drops the subscription at once, so the callback never runs. A name such as `_observe_store` keeps it until the end of its scope. `.detach()` keeps the callback until one of the entities is gone; `main.rs` uses it for an app-wide handler.

**`observe` or `subscribe`?** `notify` says "something changed, look again". An event (`EventEmitter<E>` and `cx.emit`) says "this happened" and carries data. We only need the first: the store always holds the full current state.

## Input

### Actions

**What.** Named commands, separate from the keys that trigger them. `actions!` declares unit structs, `bind_keys` maps keys, `.on_action` handles them (`views/shell.rs`).

**Why.** The same action can come from a key, a menu or a test, and keys can later be configured.

**React.** Like dispatching a typed command that travels up the tree from the focused element.

**Inside.** The path from the focused element to the root is walked down (capture), then up (bubble). `cx.on_action` in `bind_keys` registers an app-wide handler, which we use for `Quit`.

**Mistake.** Handling an action on an element that is not an ancestor of the focused one. It is never called.

### Focus

**What.** A `FocusHandle` is an identity for "the thing that has focus". It lives in the view, and `.track_focus(&handle)` connects it to an element. `.focusable()` creates one for an element with an ID.

**Our setup.** `Shell` focuses its own handle on start, so shortcuts work before anything is selected. Each control is a tab stop (`control` in `components.rs`), and Tab is an ordinary action calling `window.focus_next(cx)`.

**A real bug.** After a successful retry the focused Retry button disappeared. Nothing had focus, so Ctrl+1 stopped working. The browser would fall back to `body`; GPUI does not. The fix:

```rust
let focus_lost = cx.on_focus_lost(window, |shell, window, cx| {
    shell.focus_handle.focus(window, cx);
});
```

**Mistakes.** Removing the tab stop from a disabled control loses focus the same way. Ours keep it and only ignore input. Use `focus_visible` rather than `focus` for the ring, so that mouse clicks do not show it.

### Event propagation

- **Mouse and key handlers** pass events on by default. `cx.stop_propagation()` stops them.
- **Action handlers** stop by default in the bubble phase. `cx.propagate()` passes the action on.
- **Keyboard click:** `on_click` also fires for Enter and Space, but on key **release**. `simulate_keystrokes` in 0.3.0 sends only the press, so `Ui::activate` in our tests sends a `KeyUpEvent` itself.

`cx.listener` adapts a method on the view to the handler signature and holds the view weakly:

```rust
.on_click(cx.listener(|shell, _, _, cx| shell.toggle_simulator(cx)))
```

Handlers are `'static`: they own what they capture. Hence `move` and cloned handles. There is no `useCallback`, because nothing compares closures.

## Async

### Tasks and the foreground

**What.** `cx.spawn` runs a future on the UI thread. It may touch entities between `await` points and need not be `Send`.

**Why.** All UI state lives on one thread, so no locks are needed.

**Ownership.** `Task<T>` is cancelled when dropped. Store it, `.await` it or call `.detach()`. `HardwareStore` stores its tasks, so closing the store stops the backend. A test relies on this: `stop_backend` replaces the task to simulate a crash.

**React.** Like an `AbortController` tied to the component, without having to remember it.

**Mistake.** Long computation in `spawn`. It blocks the UI exactly like a long synchronous function in JavaScript.

### Background executor

**What.** `cx.background_spawn` runs a `Send` future on a thread pool. It cannot access entities, so results return through a value or a channel.

**Our use.** `backend::run` owns the simulator and only talks through channels. The compiler enforces the boundary: a backend that tried to capture an entity would not compile. The real daemon client will take the same place.

**Timers.** `executor.timer(delay)` and `executor.now()` use virtual time in tests, so one hour passes instantly with `advance_clock`. `std::thread::sleep` or `Instant::now()` would break that.

**Performance.** `backend::run` sets a timer only when the next visible change is due, and none when the window is hidden. A fixed `setInterval`-style tick would wake the CPU for nothing. Numbers are in [performance.md](../performance.md).

## Layout and styling

**What.** Taffy computes flexbox and grid. Method names follow Tailwind: `.flex_1()`, `.gap(px(8.))`, `.items_center()`.

**Differences from CSS.** No stylesheets or selectors. Text styles such as colour and font are inherited; other styles are not. `px` is logical, so scale 1.7 needs no work from us. There are no media queries: `Shell::render` compares `window.viewport_size()` with a constant.

**Mistakes, known from CSS.** Flex children refuse to shrink below their content, so scrolling and wrapping need `.min_h_0()` and `.min_w_0()` on the parent chain. A container with rounded corners does not round its children; our section rows once covered the bottom corners, and now only draw top borders.

**Conditional parts.** `.when(cond, |el| ...)` and `.when_some(option, |el, value| ...)` keep the chain readable. `.children(option)` renders zero or one element.

**Theme.** `Theme` is a `Global`, read with `cx.theme()`. Colours are `Copy`, so take them into a local before a `move` closure, as `Button` does with `hover`.

**Fonts.** On Linux, GPUI's system font is IBM Plex Sans, which is rarely installed. `theme.rs` picks an installed font instead.

## Accessibility

There is no semantic HTML. A `div` is invisible to a screen reader until it has an ID, `.role(...)` and `.aria_label(...)`. All our interactive components get these from `control` in `components.rs`. Not yet checked with Orca.

## Testing

`#[gpui::test]` provides an app with virtual time and no real window. Our `Ui` helper in `views/tests.rs` follows the idea of Testing Library: press keys, click by name, check what is shown. `debug_bounds(name)` finds elements marked with `.debug_selector(...)`.

After a change, call `run_until_parked()` so that tasks and effects finish.

## Not used yet

- **Custom rendering.** `ProgressBar` is made of three `div`s. When we draw graphs (v0.6), `canvas(prepaint, paint)` is the first choice: two closures that receive the bounds. A full `Element` implementation is only needed for custom layout or state between frames.
- **`.cached(...)`.** Worth trying when a profile shows that rendering a view is expensive. Remember rule 4 and the stale row above.
- **`uniform_list`** for long lists, **animations** and **events** (`EventEmitter`).
