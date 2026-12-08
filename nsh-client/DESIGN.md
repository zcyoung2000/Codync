# Codync desktop TSX

Primary target: macOS desktop. Windows/Linux use the same TSX semantics but remain unverified. Mobile, browser and TUI are not release targets of this rewrite.

Retain Codync's compact rail, roster, conversation and optional inspector. No separate global top bar, back/forward controls or duplicated window decoration. The native traffic lights sit in the first 56-point content band. Main task: select a Bot, read its conversation and send a message. The Host owns domain data; Rust owns protocol workers; TSX owns drafts, filters, dialogs and navigation.

Colors are semantic tokens in theme.json. Typography uses text-xs/sm/base/lg, normal/semibold. Spacing follows the four-point scale; buttons are 32 points and icon slots 16 points. Shared controls live in src/ui and wrap nsh/base. SVG icons use one Lucide-compatible stroke family. Status always includes text. Reading content is selectable; control containers are not.

## Motion inventory

| Surface/change | Tool | Token | Reduced motion |
| --- | --- | --- | --- |
| Button hover and press | native state style transition | instant 100 ms, settle 150 ms | duration 0 |
| Rail/roster selection | background transition | instant | duration 0 |
| Page and detail panel changes | native fade | settle | none |
| Dialog/menu opening and dismissal | nsh/base animation | fade | framework reduced motion |
| Streamed message content | retained TextView binding | immediate data update | identical |
| Loading/empty/error result replacement | fade on surface | settle | none |

Motion and light/dark finishing checks require actual rendered screenshots and remain pending until recorded in the validation report.
