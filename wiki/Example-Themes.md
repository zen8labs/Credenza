Two small themes to learn from, complete. To try one, make a folder for it in `themes/` in the [data folder](Installation#where-credenza-keeps-its-data), and save each file below in it under its name. [Making a Theme](Making-a-Theme) explains what the files are for.

- [Light](#light) only sets colors, and lets users change some
- [Carousel](#carousel) also replaces three surfaces

## Light

### theme.toml

```toml
name = "Light"
version = "1.0"
contract_version = 7

[fields]
background = "#f4f5f8"
surface = "#ffffff"
surface-focused = "#2b6fff"
text = "#15171e"
text-dim = "#5b6273"
border = "#d9dce4"
radius = 12
scrim = 0.8

[fields.accent]
type = "color"
value = "#2b6fff"
configurable = true
label = "Accent color"
options = [
    "#b3202a", "#a14a00", "#7a5c00", "#2c7030", "#0b6e66",
    "#1b62b0", "#5644c4", "#9c2a72",
]

[fields.border-focused]
type = "color"
value = "#2b6fff"
configurable = true
label = "Focus color"
options = [
    "#b3202a", "#a14a00", "#7a5c00", "#2c7030", "#0b6e66",
    "#1b62b0", "#5644c4", "#9c2a72",
]

[fields.gap]
type = "number"
value = 14
configurable = true
label = "Space between cards"
min = 4
max = 32
step = 2

[fields.collections-view]
type = "choice"
value = "grid"
configurable = true

[fields.items-view]
type = "choice"
value = "grid"
configurable = true
```

## Carousel

A wheel of covers over a wide description.

### theme.toml

```toml
# A sample theme after EmulationStation: a wheel of covers over a full-width
# description. It is made for one-row views, and suggests them.
name = "Carousel"
version = "1.0"
contract_version = 7

[fields]
background = "#14110f"
surface = "#231d1a"
text = "#fbf3ea"
text-dim = "#a89a8c"
border = "#3a302a"
border-focused = "#ffb454"
radius = 4
caption-height = 30
motion = 220
scrim = 0.6
detail-placement = "bottom"
detail-size = 230
list-detail-placement = ""
list-detail-size = 0
row-detail-placement = ""
row-detail-size = 0
backdrop-blur = true

[fields.accent]
type = "color"
value = "#ffb454"
configurable = true
label = "Accent color"
options = [
    "#ff6b6b", "#ffb454", "#ffd84a", "#8fe06a", "#3fd0c0",
    "#5cc8ff", "#9db8ff", "#d0a8ff", "#ff9ccb",
]

[fields.gap]
type = "number"
value = 14
configurable = true
label = "Space between cards"
min = 4
max = 32
step = 2

[fields.collections-view]
type = "choice"
value = "carousel"
configurable = true

[fields.items-view]
type = "choice"
value = "carousel"
configurable = true
```

### library-view.slint

```slint
// Draws carousels as a wheel on a band of light, and leaves the other view
// types to Credenza's own LibraryView.

import { CardData, Theme } from "@credenza/contract.slint";
import { LibraryView as BuiltInView } from "@credenza/surfaces/library-view.slint";
import { PickCard } from "@credenza/surfaces/pick.slint";
import { ItemCard } from "@theme/item-card.slint";

component Wheel inherits Rectangle {
    in property <[CardData]> cards;
    in property <int> focused-index;
    in property <bool> square-covers;
    in property <bool> active;

    // Beside the focused card, the others have this size.
    property <float> others: 0.62;
    property <length> card-height: min(self.height, 460px);
    property <length> cover-height: card-height - Theme.caption-height;
    property <length> card-width: square-covers ? cover-height : cover-height / 1.4;
    property <length> pitch: card-width * others + Theme.gap;

    // The index of the card in the middle, on its way to the focused one.
    property <float> position: root.focused-index;
    animate position { duration: Theme.motion; easing: ease-out-quad; }

    clip: true;

    Image {
        width: 100%;
        height: root.card-height * 0.72;
        source: @image-url("band.svg");
        image-fit: fill;
    }
    for card in root.cards: ItemCard {
        property <float> offset: card.index - root.position;
        property <float> near: max(0, 1 - abs(offset));
        property <float> scale: root.others + (1 - root.others) * near;

        x: (root.width - self.width) / 2 + offset * root.pitch + max(-1, min(1, offset)) * root.card-width * (1 - root.others) / 2;
        y: (root.height - self.height) / 2;
        z: near;
        width: root.card-width * scale;
        height: root.card-height * scale;
        visible: !card.blank;
        data: card;
        focused: card.index == root.focused-index;
        active: root.active;

        PickCard { data: card; }
    }
}

export component LibraryView inherits Rectangle {
    in property <string> view-type;
    in property <[[CardData]]> rows;
    in property <int> columns: 1;
    in property <int> list-revision;
    in property <[CardData]> cards;
    in property <int> count;
    in property <bool> square-covers;
    in property <int> focused-index;
    in property <bool> active;

    if root.view-type == "carousel": Wheel {
        width: 100%;
        height: 100%;
        cards: root.cards;
        focused-index: root.focused-index;
        square-covers: root.square-covers;
        active: root.active;
    }
    if root.view-type != "carousel": BuiltInView {
        width: 100%;
        height: 100%;
        view-type: root.view-type;
        rows: root.rows;
        columns: root.columns;
        list-revision: root.list-revision;
        cards: root.cards;
        count: root.count;
        square-covers: root.square-covers;
        focused-index: root.focused-index;
        active: root.active;
    }
}
```

### item-card.slint

```slint
// A cover with a one-line caption; the cards without focus are dimmed.

import { CardData, Theme } from "@credenza/contract.slint";
import { Cover } from "@credenza/surfaces/cover.slint";

export component ItemCard inherits Rectangle {
    in property <CardData> data;
    in property <bool> focused;
    in property <bool> active;

    if !data.blank: Rectangle {
        opacity: root.focused ? 1 : 0.55;
        animate opacity { duration: Theme.motion; }

        Rectangle {
            x: Theme.focus-growth;
            y: Theme.focus-growth;
            width: parent.width - 2 * Theme.focus-growth;
            height: parent.height - Theme.caption-height - 2 * Theme.focus-growth;
            border-radius: Theme.radius;
            background: data.has-cover ? Theme.surface : hsv(data.hue, Theme.placeholder-saturation, Theme.placeholder-value);

            if data.has-cover: Cover { source: data.cover; }
            if !data.has-cover: Text {
                x: 8px;
                y: 8px;
                width: parent.width - 16px;
                height: parent.height - 16px;
                text: data.title;
                color: white;
                font-size: Theme.font-title;
                font-weight: 700;
                horizontal-alignment: center;
                vertical-alignment: center;
                wrap: word-wrap;
                overflow: elide;
            }
            if root.focused: Rectangle {
                border-radius: Theme.radius;
                border-width: 3px;
                border-color: root.active ? Theme.border-focused : Theme.border;
            }
        }
        Text {
            y: parent.height - Theme.caption-height;
            width: 100%;
            height: Theme.caption-height;
            text: data.title;
            color: root.focused ? Theme.text : Theme.text-dim;
            font-size: Theme.font-badge;
            horizontal-alignment: center;
            vertical-alignment: center;
            overflow: elide;
        }
    }
}
```

### detail-pane.slint

```slint
// A wide pane: the title and the facts on the left, the description beside them.

import { DetailData, Texts, Theme } from "@credenza/contract.slint";

export component DetailPane inherits Rectangle {
    in property <DetailData> detail;
    in property <bool> has-detail;
    in property <bool> has-cover;
    in property <image> cover;

    border-radius: Theme.radius;
    background: Theme.surface.with-alpha(Theme.pane-opacity);
    border-width: 1px;
    border-color: Theme.border;

    HorizontalLayout {
        padding: 20px;
        spacing: 28px;

        VerticalLayout {
            width: 34%;
            alignment: start;
            spacing: 8px;

            Text {
                text: root.detail.badge;
                color: Theme.accent;
                font-size: Theme.font-badge;
                font-weight: 700;
            }
            Text {
                text: root.detail.title;
                color: Theme.text;
                font-size: 26px;
                font-weight: 800;
                overflow: elide;
            }
            Text {
                text: root.detail.subtitle;
                color: Theme.text;
                font-size: Theme.font-body;
                overflow: elide;
            }
            Text {
                text: root.detail.facts;
                color: Theme.text-dim;
                font-size: Theme.font-badge;
                wrap: word-wrap;
            }
        }
        VerticalLayout {
            horizontal-stretch: 1;
            spacing: 8px;

            Text {
                vertical-stretch: 1;
                min-height: 0px;
                preferred-height: 0px;
                text: root.detail.description;
                color: Theme.text;
                font-size: Theme.font-body;
                wrap: word-wrap;
                overflow: elide;
            }
            if root.detail.credit != "": Text {
                text: Texts.credit + " " + root.detail.credit;
                color: Theme.text-dim;
                font-size: Theme.font-badge;
            }
        }
    }
}
```

### band.svg

```xml
<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="200" preserveAspectRatio="none">
  <defs>
    <linearGradient id="fade">
      <stop offset="0" stop-color="#fbf3ea" stop-opacity="0"/>
      <stop offset="0.5" stop-color="#fbf3ea" stop-opacity="0.22"/>
      <stop offset="1" stop-color="#fbf3ea" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="200" fill="url(#fade)"/>
  <rect width="1200" height="2" fill="url(#fade)"/>
  <rect y="198" width="1200" height="2" fill="url(#fade)"/>
</svg>
```
