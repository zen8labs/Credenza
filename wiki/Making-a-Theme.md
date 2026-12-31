A theme changes how one tab of Credenza looks: games, video, music, comics or photos. It can be as small as a few colors, or replace all seven surfaces that a page is made of. To use themes, see [Themes](Themes).

Surfaces are written in [Slint](https://slint.dev). Credenza loads them while it runs, so you do not have to build anything: save a file, and the window shows the change.

- [Quick start](#quick-start)
- [Commands](#commands)
- [Files](#files)
- [What a theme cannot change](#what-a-theme-cannot-change)
- [Working with an AI agent](#working-with-an-ai-agent)
- [When something is wrong](#when-something-is-wrong)
- [Reference](#reference)

## Quick start

1. Copy a theme that comes with Credenza:

   ```sh
   credenza theme new "My theme" --from netflix
   ```

   For the Flatpak, `credenza` is `flatpak run io.github.magiskboy.Credenza`.
2. Open a preview with a sample library, using the folder that the command prints:

   ```sh
   credenza theme preview <folder>
   ```
3. Edit `theme.toml` and the `.slint` files. The preview follows each time you save.
4. Check it, and make a `.zip` to share:

   ```sh
   credenza theme check <folder>
   credenza theme pack <folder>
   ```

There are also two small [example themes](Example-Themes): one only sets colors, and the other replaces three surfaces.

## Commands

| | |
|---|---|
| `credenza theme new <name>` | Create a theme. `--content video` says what it is for: `games`, `video`, `music`, `comics`, `photos`, or several with commas. `--from <theme>` starts with a copy, `--in <folder>` puts it somewhere else than your `themes` folder |
| `credenza theme check <folder or .zip>` | List mistakes, with file and line |
| `credenza theme preview <folder>` | Show it with a sample library. Your own library and settings are not touched |
| `credenza theme preview <folder> --screenshots` | Write a picture of every screen instead |
| `credenza theme pack <folder>` | Check it, and write the `.zip` |

These themes can be copied with `--from`:

| Tab | Themes |
|---|---|
| Games | `default`, `ps4`, `xbox360` |
| Video | `netflix`, `plex`, `cinema` |
| Music | `spotify`, `cover-flow`, `vinyl` |
| Comics | `bookshelf`, `manga`, `pop-art` |
| Photos | `gallery` |

## Files

```text
my-theme/
  theme.toml           required
  item-card.slint      any of the seven surfaces, all optional
  library-view.slint
  list.slint
  carousel.slint
  detail-pane.slint
  shelf-row.slint
  backdrop.slint
  band.svg             images, fonts and other .slint files they use
```

Themes are in `themes/` in the [data folder](Installation#where-credenza-keeps-its-data), as a folder or a `.zip`. Choose yours in **Settings**, on the page of the content type. Credenza remembers it by the name of the folder or archive.

- **Live reload:** while the theme you use is a folder, saving a file reloads the window, with the same item in focus. After a mistake, the window stays as it was, and the log says what is wrong. Archives are not watched.
- **For a single run:** `CREDENZA_THEME=my-theme` uses it for every type it is made for. Separate several with commas. `default` is the built-in theme.

## What a theme cannot change

Home, Settings, search, tabs, menus, the filter and dialogs belong to Credenza, so there is always a way back. They take their hue from the theme's `background`, or from `accent` if that is gray, and are light over a light page and dark over a dark one.

What the buttons do is the same in every theme, too. Themes cannot have sounds of their own yet.

## Working with an AI agent

`new` also writes `AGENTS.md`, a guide for AI agents, and `reference/`, with the contract, the built-in surfaces and examples. Start your agent in the folder of the theme and describe what you want. It can check and look at its work with the commands above.

`pack` leaves these files out, as well as `screenshots/` and hidden files.

## When something is wrong

Credenza falls back to the default theme for that tab, shows a notice, and writes the reason to the [log](Troubleshooting#reading-the-log).

A `.zip` is refused if it is larger than 64 MiB, unpacks to more than 256 MiB, has more than 2,000 files, or contains links or paths that lead out of it.

Themes that come with Credenza may draw their backdrop with a shader in place of `backdrop.slint`. To see your changes to that file in a copy, set `CREDENZA_SHADERS=0`.

# Reference

<!-- reference -->
## theme.toml

```toml
name = "My theme"
version = "1.0"
author = "Me"            # optional
contract_version = 7     # the version of the contract the theme is made for
content = ["video"]      # optional: "games", "video", "music", "comics", "photos"; all if left out

[fields]
background = "#14110f"
accent = "#ffb454"
radius = 4
detail-placement = "bottom"
collections-view = "carousel"
```

`contract_version` must be the one Credenza has. It is raised whenever a change to the
contract would break themes.

`[fields]` has all values of the theme: Credenza's design tokens, the view types, and what the theme
has of its own. A field is a plain value, as above, or is written in full for users to
[change it](#fields-users-can-change).

## Design tokens

Colors are `#rrggbb` or `#rrggbbaa`, lengths are logical pixels, times are
milliseconds. All are optional, and a value of the wrong type is an error. A name that is not here is
a field of the theme's own; `theme check` warns of one that no file uses, as it may be misspelled.

| Token | Default | What it is for |
|---|---|---|
| `background` | `#0b0b0d` | The window |
| `surface` | `#1a1a1e` | Panes |
| `surface-focused` | `#c80813` | What is in focus |
| `text`, `text-dim` | `#ffffff`, `#a6a6ad` | Main and secondary text |
| `accent` | `#ff4a53` | Labels |
| `border`, `border-focused` | `#34343a`, `#ffffff` | Outlines |
| `gap` | 14 | Space between cards |
| `radius` | 4 | Corners |
| `caption-height` | 46 | The text under a cover |
| `focus-growth` | 5 | How much smaller other covers are, on each side |
| `motion`, `fade` | 200, 450 | Moving, and changing the backdrop |
| `scrim` | 0.6 | How strongly the background covers the backdrop |
| `pane-opacity` | 0.72 | How solid the panes are |
| `placeholder-saturation`, `placeholder-value` | 0.45, 0.42 | Cards without a cover |
| `backdrop-blur` | `false` | Whether the picture behind the screen is blurred; a cover standing in for a missing background always is |
| `detail-placement` | `"right"` | `"left"`, `"right"`, `"top"`, `"bottom"` or `"none"` |
| `detail-size` | 320 | The width of the detail pane, or its height at the top or bottom |
| `list-detail-placement`, `list-detail-size` | `"left"`, 600 | The same for lists; `""` and 0 for no difference |
| `row-detail-placement`, `row-detail-size` | `"top"`, 250 | The same for shelves and carousels |
| `font-family` | `""` | Empty for the system's font |
| `font-heading`, `font-title`, `font-body`, `font-badge` | 22, 18, 15, 13 | Text sizes |

## View types

| Field | What it is for |
|---|---|
| `collections-view` | How a tab shows its collections |
| `items-view` | How an opened collection shows its items |

They are `"grid"`, which is the default, `"list"`, `"shelf"` or `"carousel"`. The user can choose
another one, in Settings and in the filter panel, only where the field is `configurable`; `options`
can leave some out. In the results of a search, and in collections opened from Home, the theme has no say.

```toml
[fields.items-view]
type = "choice"
value = "shelf"
options = ["shelf", "carousel"]
configurable = true
```

## Fields users can change

Not everybody who uses a theme wants to write one. So its maker marks the values that can be
changed without breaking it. Credenza shows those in Settings, on the page of the type, under
"Customize theme":

```toml
[fields.accent]
type = "color"
value = "#ffb454"
configurable = true
label = "Accent color"

[fields.gap]
type = "number"
value = 14
min = 4
max = 32
step = 2
configurable = true
label = "Space between cards"

[fields.radius]          # not marked, so only the theme's maker sets it
type = "number"
value = 4
```

| `type` | `value` | What users choose from |
|---|---|---|
| `color` | `"#rrggbb"` or `"#rrggbbaa"` | `options`, or else a palette of Credenza's |
| `number` | A number | From `min` to `max`, which it needs, by `step`, or else by 1 |
| `bool` | `true` or `false` | On and off |
| `choice` | A text | `options`, which it needs |
| `font` | The name of a font family; `""` for the system's | `options`, which it needs |

- `label` is what users see, and `option_labels` has names for the `options`, as many as there are.
  Without them a text is shown as it is, and a color without a name.
- The theme's own value is always among the choices.
- Mark only what goes with every other choice: text must stay legible in every color you offer.
- Credenza keeps what a user changes, for each theme and type, and they can take it back. The files of the
  theme stay as they are, and a new version of it brings new values for all the rest. A kept value
  that is no longer among the choices does not count.

### Fields of your own

A field that is no design token is the theme's own. Its files read it from `Fields`:

```toml
[fields.shine]
type = "number"
value = 0.4
min = 0
max = 1
step = 0.1
configurable = true
label = "Shine"
```

```slint
import { Fields } from "@theme/fields.slint";

Rectangle { background: white.with-alpha(Fields.shine); }
```

Credenza makes that file, so a theme has none called `fields.slint`. A number is a `float` in it, so a
length is `Fields.width * 1px`; a color is a `color`, and a choice or a font a `string`. Names have
small letters, digits and `-`.

## Surfaces

A surface is a [Slint](https://slint.dev) file exporting one component. The
built-in ones, which can be imported as `@credenza/surfaces/…`, are the best starting point.
Leave out a file and Credenza uses the built-in one.

Declare every property listed, with its type: Credenza's shell and the built-in
surfaces set them all, and a missing one is a compile error.

**`ItemCard`** (`item-card.slint`): one card.

| Property | Type | |
|---|---|---|
| `data` | `CardData` | What to show; nothing if `data.blank` |
| `focused` | `bool` | Whether this card has focus |
| `active` | `bool` | Whether navigation is in the cards, not in the tabs or the filter panel |

**`LibraryView`** (`library-view.slint`): the cards of a tab or collection.

| Property | Type | |
|---|---|---|
| `view-type` | `string` | `"grid"`, `"list"`, `"shelf"` or `"carousel"` |
| `rows` | `[[CardData]]` | In a grid: rows of `columns` cards |
| `columns` | `int` | |
| `list-revision` | `int` | Changes when `rows` becomes another list |
| `cards` | `[CardData]` | In a list, shelf or carousel: the cards near focus; see below |
| `count` | `int` | How many cards there are in all |
| `square-covers` | `bool` | Whether covers are square, as for music |
| `focused-index` | `int` | |
| `active` | `bool` | As above |

The view type decides how focus moves: by
`columns` in a grid, up and down in a list, left and right in the other two. Draw
each so that this makes sense. To change only some of them, leave out this file and
replace `CardList`, `Carousel`, `ShelfRow` or `ItemCard`, which the built-in view uses.

**`CardList`** (`list.slint`) and **`Carousel`** (`carousel.slint`): the list and the
carousel of the built-in `LibraryView`, for a theme to replace one of them alone.

| Property | Type | |
|---|---|---|
| `cards`, `count`, `focused-index`, `active` | | As in `LibraryView` |
| `square-covers` | `bool` | Only for `Carousel` |

**`ShelfRow`** (`shelf-row.slint`): the shelf of the built-in `LibraryView`.

| Property | Type | |
|---|---|---|
| `title` | `string` | Empty; only the shelves on Home, which are Credenza's, have one |
| `cards`, `count`, `focused-index`, `square-covers`, `active` | | As in `LibraryView` |
| `focused` | `bool` | Whether focus is on this shelf |

**`DetailPane`** (`detail-pane.slint`): what is known about the focused card.

| Property | Type | |
|---|---|---|
| `detail` | `DetailData` | Unknown texts are empty |
| `has-detail` | `bool` | Whether any card has focus |
| `has-cover`, `cover` | `bool`, `image` | |

Show `detail.credit`: some services require it. Leave out `detail.location`, a file path, and
anything that explains how to use Credenza. The pane draws its own frame, if it
wants one. While the filter panel is open it takes the place of the pane.

**`Backdrop`** (`backdrop.slint`): everything behind the rest, as large as the window.

| Property | Type | |
|---|---|---|
| `first`, `second`, `show-second` | `image`, `image`, `bool` | Two pictures to fade between; `show-second` says which one is current |
| `has-image` | `bool` | Whether there is a picture |
| `covered` | `bool` | Whether the filter panel is over it, which must stay legible |

It is there again, with the pictures blurred, behind the glass of the tabs, of menus and of the filter panel.

Without a `backdrop.slint` a theme has the built-in one, in its own colors, which Credenza draws with
a shader: the fastest there is. One of its own is drawn by Slint.

`CardData` and `DetailData` are described in `shared.slint`, beside `contract.slint`.

### Cards in a row

`cards` holds only the cards near the focused one, in no particular order. Place
each by its `index`, and animate a position rather than the cards:

```slint
property <float> position: root.focused-index;
animate position { duration: Theme.motion; easing: ease-out; }

for card in root.cards: ItemCard {
    x: (root.width - self.width) / 2 + (card.index - root.position) * 200px;
    visible: !card.blank;
    data: card;
    focused: card.index == root.focused-index;
    active: root.active;
}
```

### The mouse

For cards to be clicked, put `PickCard` over each card that a surface places. The wheel and the
right button work without it.

```slint
import { PickCard } from "@credenza/surfaces/pick.slint";

for card in root.cards: ItemCard {
    // As above.
    data: card;

    PickCard { data: card; }
}
```

The built-in surfaces have these, `lines.slint` and `rows.slint` too, so an `ItemCard` of your own needs nothing.

### Keeping it smooth

Slint draws some things into a picture of their own first, again for every frame in
which they change. Avoid them for what moves or changes size, above all in many cards:

- `opacity` on an element with children. Fade the texts and images one by one.
- `clip` with a `border-radius`, which `cover.slint` has unless its radius is 0.
- `drop-shadow-blur`.
- `glass.slint`, which draws the whole backdrop again and clips it to round corners.

Draw no more than is seen: put `if` around the inside of cards out of view, and do not
stack pictures or gradients as large as the window. `SLINT_DEBUG_PERFORMANCE=refresh_lazy,console`
prints the frame rate.

### Imports

| Path | |
|---|---|
| `@credenza/contract.slint` | `Theme`, `CardData`, `DetailData`, `Scene`, the blurred backdrop, and `Texts`, words in the language of the user |
| `@credenza/surfaces/…` | The built-in surfaces, and parts: `cover.slint`, `lines.slint` and `rows.slint` (plain lists), `art.slint` (a cover or, without one, the title, and how far the user is with it), `standing.slint` (only the latter), `story.slint` (the texts of a detail pane), `pictures.slint` (the two pictures of a backdrop), `glass.slint` (frosted glass over the backdrop), `reflection.slint` (a mirror image), `appear.slint` (an animation each time something changes) and `pick.slint` (what can be clicked) |
| `@theme/item-card.slint` | The theme's surface, or the built-in one if it has none |
| `@theme/fields.slint` | `Fields`, the values the theme has of its own |
| `other.slint`, `@image-url("band.svg")` | The theme's own files |

Other files cannot be imported.

Use `Texts` for words of your own, so that they follow the language of Credenza:
`Texts.nothing-to-show`, `Texts.open`, `Texts.play`, and `Texts.credit`, which comes right
before `DetailData.credit`. For a button beside the details, `DetailData.action` says what
confirming the card does, such as "Resume". Everything else in the data is in the right language already.

<!-- /reference -->
