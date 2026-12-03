# Rust throughout, with Tauri for the widgets

MaTools is written in Rust: the MaTools Service, the network logic and the desktop side. Widgets are Tauri 2 windows drawn with HTML and CSS in the WebView2 runtime that ships with Windows 11, which lets them follow the HTML design in `design/` closely and supports frameless, pinned windows and a tray icon. The network logic lives in plain Rust crates with no Windows or UI dependency, so it builds and is tested on any OS.

## Considered Options

- **.NET 10 with WPF or WinUI 3**: mature Windows UI, but the project chose Rust.
- **Slint**: pure Rust without a web view, but the design would have to be redrawn and its free licence carries attribution or GPL terms.
- **iced or egui**: pure Rust, but far from the Windows 11 look without heavy custom styling.

## Consequences

- Widget screens are written in Svelte with TypeScript; everything else is Rust. A Rust-only frontend (Leptos) was considered and declined for its smaller ecosystem and slower builds.
