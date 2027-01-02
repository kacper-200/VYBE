import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// ---------- types (mirror src-tauri) ----------

export type Source = "embedded" | "system" | "spotify";
export type OverlayPosition = "top-left" | "top-right" | "bottom-left" | "bottom-right" | "custom";
export type OverlaySize = "compact" | "normal" | "large";
export type OverlayMode = "interactive" | "passive";
export type OverlayDisplay = "always" | "popup";
export type Theme = "graphite" | "oled";
export type Layout = "standard" | "wide" | "split";
export type Accent = "violet" | "blue" | "rose" | "emerald" | "amber";

export interface OverlaySettings {
  enabled: boolean;
  visible: boolean;
  opacity: number;
  position: OverlayPosition;
  x: number | null;
  y: number | null;
  size: OverlaySize;
  mode: OverlayMode;
  showConnection: boolean;
  showProgress: boolean;
  display: OverlayDisplay;
  popupSeconds: number;
}

export interface Shortcuts {
  playPause: string;
  next: string;
  previous: string;
  toggleOverlay: string;
  volumeUp: string;
  volumeDown: string;
}
export type ShortcutKey = keyof Shortcuts;

export interface ObsSettings {
  enabled: boolean;
  host: string;
  port: number;
  password: string;
  source: string;
  streamVolume: number;
}

export type ObsState = "off" | "connecting" | "connected" | "auth-failed" | "unreachable" | "source-missing" | "error";
export interface ObsStatus {
  state: ObsState;
  detail: string | null;
  version: string | null;
}
export interface ObsInput {
  name: string;
  kind: string;
}

export interface Settings {
  startWithWindows: boolean;
  minimizeToTray: boolean;
  startMinimized: boolean;
  alwaysOnTop: boolean;
  source: Source;
  theme: Theme;
  layout: Layout;
  accent: Accent;
  overlay: OverlaySettings;
  shortcuts: Shortcuts;
  discord: { enabled: boolean; showButton: boolean };
  obs: ObsSettings;
  hardwareAcceleration: boolean;
  autoUpdate: boolean;
  language: "auto" | "en" | "pl";
  lyrics: boolean;
  volume: number | null;
  onboarded: boolean;
}

export interface SettingsPayload {
  settings: Settings;
  shortcutErrors: Partial<Record<ShortcutKey, string>>;
  warnings: string[];
  version: string;
}

export interface Track {
  id: string;
  videoId: string | null;
  title: string;
  artist: string | null;
  album: string | null;
  artwork: string | null;
  duration: number | null;
}

export type Connection = "disconnected" | "loading" | "ready" | "no-session" | "error";

export interface PlayerState {
  source: Source;
  connection: Connection;
  detail: string | null;
  signedIn: boolean | null;
  track: Track | null;
  playing: boolean;
  position: number;
  duration: number | null;
  updatedAt: number;
  favorite: boolean;
  stillThere: boolean;
  needsAttention: boolean;
  ad: boolean;
  appName: string | null;
  canControl: boolean;
  volume: number | null;
  muted: boolean;
  repeat: "off" | "all" | "one" | null;
  queue: { name: string; index: number; length: number } | null;
}

export interface Lyrics {
  trackId: string;
  status: "loading" | "ok" | "none" | "unavailable";
  text: string | null;
  source: string | null;
}

export type ImportStatus =
  | { state: "running"; listId: string }
  | { state: "done"; name: string; count: number; playlistId: number }
  | { state: "failed"; error: string };

export interface Playlist {
  id: number;
  name: string;
  trackCount: number;
  artwork: string | null;
  createdAt: number;
  updatedAt: number;
}
export interface PlaylistEntry {
  entryId: number;
  position: number;
  track: Track;
}
export interface HistoryEntry {
  id: number;
  playedAt: number;
  track: Track;
}
export interface FavoriteEntry {
  addedAt: number;
  track: Track;
}

export interface Bootstrap {
  settings: SettingsPayload;
  player: PlayerState;
  overlayVisible: boolean;
}

export type UpdateStatus =
  | "idle"
  | "checking"
  | "up-to-date"
  | "available"
  | "downloading"
  | "ready"
  | "installing"
  | "error";

export interface UpdateState {
  status: UpdateStatus;
  current: string;
  latest: string | null;
  notes: string | null;
  progress: number | null;
  error: string | null;
  checkedAt: number | null;
}

export type StatsPeriod = "week" | "month" | "all";

export interface Stats {
  since: number | null;
  listenedMs: number;
  plays: number;
  tracks: number;
  artists: number;
  topTracks: { track: Track; plays: number; listenedMs: number }[];
  topArtists: { name: string; plays: number; listenedMs: number; artwork: string | null }[];
  /** Local dates (YYYY-MM-DD) with music, oldest first. */
  days: { day: string; listenedMs: number }[];
  firstPlay: number | null;
}

// ---------- commands ----------

export type PlayerAction = "toggle" | "play" | "pause" | "next" | "previous" | "seek" | "volume" | "volume-step" | "mute" | "repeat";

export const api = {
  bootstrap: () => invoke<Bootstrap>("get_bootstrap"),
  updateSettings: (settings: Settings) => invoke<SettingsPayload>("update_settings", { settings }),
  validateShortcut: (accelerator: string) => invoke<void>("validate_shortcut", { accelerator }),

  player: (action: PlayerAction, value?: number) => invoke<void>("player_command", { action, value: value ?? null }),
  toggleFavorite: () => invoke<boolean>("toggle_favorite"),
  playTrack: (track: Track) => invoke<void>("play_track", { track }),
  playPlaylist: (id: number, start = 0) => invoke<void>("play_playlist", { id, start }),
  playFavorites: (start = 0) => invoke<void>("play_favorites", { start }),
  clearQueue: () => invoke<void>("clear_queue"),

  ytmShow: (path?: string) => invoke<void>("ytm_show", { path: path ?? null }),
  ytmSearch: (query: string) => invoke<void>("ytm_search", { query }),
  ytmReload: () => invoke<void>("ytm_reload"),
  ytmStillThere: () => invoke<void>("ytm_confirm_still_there"),

  overlayToggle: () => invoke<void>("overlay_toggle"),
  overlaySetVisible: (visible: boolean) => invoke<void>("overlay_set_visible", { visible }),
  overlaySetPosition: (position: OverlayPosition) => invoke<void>("overlay_set_position", { position }),

  listFavorites: () => invoke<FavoriteEntry[]>("list_favorites"),
  setTrackFavorite: (track: Track, favorite: boolean) => invoke<void>("set_track_favorite", { track, favorite }),
  removeFavorite: (trackId: string) => invoke<void>("remove_favorite", { trackId }),
  listPlaylists: () => invoke<Playlist[]>("list_playlists"),
  createPlaylist: (name: string) => invoke<number>("create_playlist", { name }),
  renamePlaylist: (id: number, name: string) => invoke<void>("rename_playlist", { id, name }),
  deletePlaylist: (id: number) => invoke<void>("delete_playlist", { id }),
  playlistTracks: (id: number) => invoke<PlaylistEntry[]>("get_playlist_tracks", { id }),
  addToPlaylist: (id: number, track: Track) => invoke<void>("add_to_playlist", { id, track }),
  addCurrentToPlaylist: (id: number) => invoke<void>("add_current_to_playlist", { id }),
  removeFromPlaylist: (id: number, entryId: number) => invoke<void>("remove_from_playlist", { id, entryId }),
  movePlaylistEntry: (id: number, entryId: number, delta: number) =>
    invoke<void>("move_playlist_entry", { id, entryId, delta }),
  listHistory: (limit = 100) => invoke<HistoryEntry[]>("list_history", { limit }),
  clearHistory: () => invoke<void>("clear_history"),
  stats: (period: StatsPeriod) => invoke<Stats>("get_stats", { period }),
  clearStats: () => invoke<void>("clear_stats"),
  /** Both open a file dialog; null = cancelled. */
  exportLibrary: () => invoke<string | null>("export_library"),
  importLibrary: () => invoke<{ favorites: number; playlists: number; plays: number } | null>("import_library"),
  obsStatus: () => invoke<ObsStatus>("obs_status"),
  obsListInputs: () => invoke<ObsInput[]>("obs_list_inputs"),
  obsCreateSource: () => invoke<string>("obs_create_source"),

  minimize: () => invoke<void>("main_minimize"),
  quit: () => invoke<void>("quit_app"),
  restart: () => invoke<void>("restart_app"),
  openSpotify: (query?: string) => invoke<void>("open_spotify", { query: query ?? null }),
  updateState: () => invoke<UpdateState>("update_state"),
  getLyrics: () => invoke<Lyrics | null>("get_lyrics"),
  importPlaylist: (url: string) => invoke<void>("import_ytm_playlist", { url }),
  updateCheck: () => invoke<UpdateState>("update_check"),
  updateInstallNow: () => invoke<void>("update_install_now"),
};

// ---------- events ----------

export const EVT = {
  player: "vybe://player",
  settings: "vybe://settings",
  library: "vybe://library",
  navigate: "vybe://navigate",
  overlayVisible: "vybe://overlay-visible",
  overlayPopup: "vybe://overlay-popup",
  obs: "vybe://obs",
  update: "vybe://update",
  lyrics: "vybe://lyrics",
  import: "vybe://import",
} as const;

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => cb(e.payload));
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong";
}
