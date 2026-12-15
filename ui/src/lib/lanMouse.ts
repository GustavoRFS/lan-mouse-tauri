import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { FrontendEvent, FrontendRequest } from "../types/ipc";

export function sendRequest(request: FrontendRequest): Promise<void> {
  return invoke("send_frontend_request", { request });
}

export function listenFrontendEvents(
  handler: (event: FrontendEvent) => void,
): Promise<UnlistenFn> {
  return listen<FrontendEvent>("frontend-event", ({ payload }) => handler(payload));
}
