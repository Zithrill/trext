---
title: Demo
tags: [test, markdown]
---

# T-Rext demo

A paragraph with **bold**, *italic*, ~~struck~~, `inline code` and a [link](https://example.com). Long enough that it has to wrap across more than one line in a narrow pane, to show the word wrapping at work.

## Lists

- one
- two with a [relative link](other.md#second-part)
  - nested item
    - deeper
1. first
2. second

- [x] done
- [ ] todo

## Table

| Name | Value | Notes |
| --- | ---: | :---: |
| alpha | 1 | the first letter of the Greek alphabet, used here to force a wrap |
| beta | 22 | `code` |

## Code

```rust
// A comment
fn main() {
    let greeting = "hello";
    println!("{greeting} {}", 42);
}
```

```diff
- old line
+ new line
```

> A block quote with *emphasis*,
> on two lines.

### Image

![A test card](card.png)

Text after the image. Visit https://www.superlogical.com/rex/docs for more.

---

<p align="center"><img src="card.png" alt="centred"><br>An HTML paragraph with <kbd>Cmd</kbd>+<kbd>K</kbd>.</p>

#### Minor heading

Last line.

## Callouts and notes

> [!NOTE]
> Useful information, with a footnote[^one].

> [!WARNING] Check the fuse first
> A callout with its own title and a second footnote[^two].

Emoji codes work :rocket: :white_check_mark: and maths too: $E = mc^2$, $\alpha_i \leq \beta^{n+1}$, but $5 and $10 stay prices.

$$
\sum_{i=0}^{n} x_i = \frac{n(n+1)}{2}
$$

<details>
<summary>Folded details</summary>
Shown open, with <b>bold</b> and a <a href="https://example.com">link</a>.
</details>

## Diagrams

```mermaid
graph TD
  A[Write plan] --> B{Approved?}
  B -->|yes| C[Build]
  B -->|no| D[Revise]
  D --> B
```

```mermaid
sequenceDiagram
  participant U as User
  participant V as Viewer
  participant A as Agent
  A->>V: writes plan.md
  V->>U: shows the change
  U->>V: comments
  V-->>A: pastes comments
```

See also [[other]] for a wiki link.

[^one]: The first note.
[^two]: The second note,
    continued on an indented line.
