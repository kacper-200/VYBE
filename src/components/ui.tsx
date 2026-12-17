import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { t, tMsg } from "../lib/i18n";
import { api, errorText, type Playlist, type Track } from "../lib/api";
import { IconDisc, IconListAdd, IconPlus } from "./Icons";

// ---------- toasts ----------

type Toast = { id: number; text: string; kind: "info" | "error" };
const ToastCtx = createContext<(text: string, kind?: Toast["kind"]) => void>(() => {});
export const useToast = () => useContext(ToastCtx);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const push = useCallback((text: string, kind: Toast["kind"] = "info") => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t.slice(-2), { id, text, kind }]);
    window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === "error" ? 5000 : 2600);
  }, []);
  return (
    <ToastCtx.Provider value={push}>
      {children}
      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.kind}`}>
            {t.text}
          </div>
        ))}
      </div>
    </ToastCtx.Provider>
  );
}

/** Wrap an async action so failures surface as a toast instead of vanishing. */
export function useAction() {
  const toast = useToast();
  return useCallback(
    async <T,>(fn: () => Promise<T>, ok?: string): Promise<T | undefined> => {
      try {
        const r = await fn();
        if (ok) toast(ok);
        return r;
      } catch (e) {
        toast(tMsg(errorText(e)), "error");
        return undefined;
      }
    },
    [toast],
  );
}

// ---------- primitives ----------

export function Toggle({
  checked,
  onChange,
  label,
  hint,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  hint?: string;
  disabled?: boolean;
}) {
  return (
    <label className={`row toggle-row${disabled ? " is-disabled" : ""}`}>
      <span className="row-text">
        <span className="row-label">{label}</span>
        {hint && <span className="row-hint">{hint}</span>}
      </span>
      <input
        type="checkbox"
        className="switch"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
    </label>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  ariaLabel: string;
}) {
  return (
    <div className="segmented" role="radiogroup" aria-label={ariaLabel}>
      {options.map((o) => (
        <button
          key={o.value}
          role="radio"
          aria-checked={o.value === value}
          className={o.value === value ? "is-active" : ""}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Artwork({ src, size, className = "" }: { src: string | null | undefined; size?: number; className?: string }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [src]);
  const style = size ? { width: size, height: size } : undefined;
  if (!src || failed) {
    return (
      <div className={`artwork artwork-empty ${className}`} style={style}>
        <IconDisc size={size ? Math.max(14, size * 0.36) : 40} />
      </div>
    );
  }
  return (
    <img
      className={`artwork ${className}`}
      style={style}
      src={src}
      alt=""
      draggable={false}
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
    />
  );
}

/** Popover listing playlists to add a track (or the current track) to. */
export function AddToPlaylist({ track, current, compact }: { track?: Track; current?: boolean; compact?: boolean }) {
  const [open, setOpen] = useState(false);
  const [lists, setLists] = useState<Playlist[]>([]);
  const [name, setName] = useState("");
  const run = useAction();
  const ref = useRef<HTMLDivElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const [pos, setPos] = useState<React.CSSProperties>({});

  // Fixed to the window (not the scrolling column), flipped to stay on screen.
  const place = () => {
    const r = btn.current?.getBoundingClientRect();
    if (!r) return;
    const W = 230;
    const H = 260;
    const left = Math.max(8, Math.min(r.right - W, window.innerWidth - W - 8));
    const below = window.innerHeight - r.bottom;
    setPos(
      below >= H || below >= r.top
        ? { left, top: r.bottom + 6, bottom: "auto" }
        : { left, top: "auto", bottom: window.innerHeight - r.top + 6 },
    );
  };

  useEffect(() => {
    if (!open) return;
    place();
    api.listPlaylists().then(setLists).catch(() => setLists([]));
    const reposition = () => place();
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
    };
  }, [open]);

  const add = async (id: number, plName: string) => {
    await run(
      () => (current || !track ? api.addCurrentToPlaylist(id) : api.addToPlaylist(id, track)),
      t("Added to {name}", { name: plName }),
    );
    setOpen(false);
  };
  const create = async () => {
    const n = name.trim();
    if (!n) return;
    const id = await run(() => api.createPlaylist(n));
    if (id !== undefined) {
      setName("");
      await add(id, n);
    }
  };

  return (
    <div className="popover-anchor" ref={ref}>
      <button
        ref={btn}
        className={compact ? "icon-btn sm" : "icon-btn"}
        title={t("Add to playlist")}
        aria-label={t("Add to playlist")}
        aria-expanded={open}
        disabled={!current && !track}
        onClick={() => setOpen((o) => !o)}
      >
        <IconListAdd size={compact ? 16 : 20} />
      </button>
      {open && (
        <div className="popover popover-fixed" role="menu" style={pos}>
          <div className="popover-title">{t("Add to playlist")}</div>
          <div className="popover-list">
            {lists.length === 0 && <div className="muted small pad">{t("No playlists yet")}</div>}
            {lists.map((p) => (
              <button key={p.id} role="menuitem" className="popover-item" onClick={() => add(p.id, p.name)}>
                <span className="ellipsis">{p.name}</span>
                <span className="muted small">{p.trackCount}</span>
              </button>
            ))}
          </div>
          <form
            className="popover-new"
            onSubmit={(e) => {
              e.preventDefault();
              create();
            }}
          >
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t("New playlist…")}
              maxLength={80}
              aria-label={t("New playlist name")}
            />
            <button type="submit" className="icon-btn sm" aria-label={t("Create playlist")} disabled={!name.trim()}>
              <IconPlus size={16} />
            </button>
          </form>
        </div>
      )}
    </div>
  );
}

/** Button that asks for a second click before doing something destructive. */
export function ConfirmButton({
  onConfirm,
  children,
  confirmText,
  className = "btn ghost danger",
  title,
}: {
  onConfirm: () => void;
  children: ReactNode;
  confirmText?: string;
  className?: string;
  title?: string;
}) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = window.setTimeout(() => setArmed(false), 3000);
    return () => window.clearTimeout(t);
  }, [armed]);
  return (
    <button
      className={`${className}${armed ? " is-armed" : ""}`}
      title={title}
      aria-label={title}
      onClick={() => {
        if (armed) {
          setArmed(false);
          onConfirm();
        } else setArmed(true);
      }}
    >
      {armed ? (confirmText ?? t("Confirm?")) : children}
    </button>
  );
}
