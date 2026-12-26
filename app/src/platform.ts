/** Running as the desktop app (Tauri), not as a web page. */
export const IN_APP = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
