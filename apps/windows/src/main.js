import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// In a normal browser during development, fake the Rust side so the UI can be worked on.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await import("./lib/devmock.js");

mount(App, { target: document.getElementById("app") });
