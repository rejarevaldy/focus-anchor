import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { call, on, popupMenu, win, type PetCard } from "../api";
import { t } from "../i18n";
import { Btn } from "../ui";

// Codex atlas: 8 columns; v1 = 9 rows, v2 = 11 rows. Row per animation state.
const COLS = 8;
const STATE_ROW: Record<string, number> = {
  idle: 0, "running-right": 1, "running-left": 2, waving: 3, jumping: 4, failed: 5, waiting: 6, running: 7, review: 8,
};
const TARGET_H = 112;
const CARD_W = 268;
const KIND_COLOR: Record<string, string> = {
  running: "var(--accent)",
  done: "var(--done)",
  error: "var(--danger)",
  info: "var(--faint)",
};

type Sheet = { img: ImageBitmap; cellW: number; cellH: number; frames: Record<string, number[]>; w: number; h: number };
type PetInfo = { state: string; running: PetCard[]; pet: { id: string; name: string; version: number } | null; pets: { id: string; name: string; current: boolean }[] };

async function loadSheet(id: string, version: number): Promise<Sheet> {
  const bytes = await call<ArrayBuffer | number[]>("pet_sheet", { id });
  const buf = bytes instanceof ArrayBuffer ? bytes : new Uint8Array(bytes).buffer;
  const img = await createImageBitmap(new Blob([buf]));
  const rows = version === 2 || img.height >= img.width * 1.35 ? 11 : 9;
  const cellW = Math.floor(img.width / COLS);
  const cellH = Math.floor(img.height / rows);
  // Keep only cells that actually contain pixels (rows are padded with empty cells).
  const probe = new OffscreenCanvas(cellW, cellH).getContext("2d", { willReadFrequently: true })!;
  const frames: Record<string, number[]> = {};
  for (const [state, row] of Object.entries(STATE_ROW)) {
    if (row >= rows) continue;
    const cols: number[] = [];
    for (let c = 0; c < COLS; c++) {
      probe.clearRect(0, 0, cellW, cellH);
      probe.drawImage(img, c * cellW, row * cellH, cellW, cellH, 0, 0, cellW, cellH);
      const data = probe.getImageData(0, 0, cellW, cellH).data;
      let visible = 0;
      for (let i = 3; i < data.length && visible < 6; i += 4) if (data[i] > 24) visible++;
      if (visible >= 6) cols.push(c);
    }
    if (cols.length) frames[state] = cols;
  }
  const scale = TARGET_H / cellH;
  return { img, cellW, cellH, frames, w: Math.round(cellW * scale), h: TARGET_H };
}

export default function Pet() {
  const [info, setInfo] = createSignal<PetInfo | null>(null);
  const [sheet, setSheet] = createSignal<Sheet | null>(null);
  const [base, setBase] = createSignal("idle");
  const [override, setOverride] = createSignal<{ state: string; until: number } | null>(null);
  const [running, setRunning] = createSignal<PetCard[]>([]);
  const [notices, setNotices] = createSignal<PetCard[]>([]);
  const [hover, setHover] = createSignal(false);
  const [pinned, setPinned] = createSignal(false);
  let root: HTMLDivElement | undefined;
  let canvas: HTMLCanvasElement | undefined;
  let frame = 0;
  let collapse: number | undefined;

  const load = async () => {
    const data = await call<PetInfo>("pet_init");
    setInfo(data);
    setBase(data.state);
    setRunning(data.running);
    setSheet(data.pet ? await loadSheet(data.pet.id, data.pet.version) : null);
    frame = 0;
  };

  const activeState = () => {
    const o = override();
    return o && Date.now() < o.until ? o.state : base();
  };
  const react = (state: string, seconds: number) => {
    if (state in STATE_ROW) {
      setOverride({ state, until: Date.now() + seconds * 1000 });
      frame = 0;
    }
  };
  const pushNotice = (card: PetCard, bubbleSeconds = 0) => {
    setNotices([card, ...notices().filter((c) => c.key !== card.key)].slice(0, 4));
    if (bubbleSeconds > 0) setTimeout(() => dismiss(card.key), bubbleSeconds * 1000);
  };
  const dismiss = (key: string) => setNotices(notices().filter((c) => c.key !== key));
  const cards = () => [...running(), ...notices()].slice(0, 6);
  const expanded = () => pinned() || hover() || cards().length <= 1;

  const draw = () => {
    const s = sheet();
    if (!s || !canvas) return;
    const state = activeState() in s.frames ? activeState() : "idle";
    const cols = s.frames[state] ?? [];
    if (!cols.length) return;
    const ctx = canvas.getContext("2d")!;
    const col = cols[frame % cols.length];
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(s.img, col * s.cellW, STATE_ROW[state] * s.cellH, s.cellW, s.cellH, 0, 0, canvas.width, canvas.height);
    frame = (frame + 1) % cols.length;
  };

  onMount(async () => {
    await load();
    void on<Record<string, unknown>>("fa://pet", (e) => {
      switch (e.type) {
        case "state":
          setBase(String(e.state));
          frame = 0;
          break;
        case "running":
          setRunning(e.items as PetCard[]);
          break;
        case "notice":
          pushNotice(e.item as PetCard);
          if (e.reaction) react(String(e.reaction), Number(e.seconds ?? 5));
          break;
        case "reaction": {
          react(String(e.state), Number(e.duration ?? 4));
          if (e.message) {
            const style = String(e.style ?? "info");
            pushNotice(
              {
                key: `react:${Date.now()}`,
                kind: (style === "done" || style === "error" ? style : "info") as PetCard["kind"],
                title: String(e.message),
                subtitle: "",
                dismissible: true,
                opens_bb: false,
                thread_id: null,
              },
              Number(e.bubble ?? 6),
            );
          }
          break;
        }
        case "reload":
          void load();
          break;
      }
    });
    const timer = setInterval(draw, 160);
    onCleanup(() => clearInterval(timer));
    await fit();
    await win.show(false);
  });

  // Grow upwards from the bottom edge so the deck never runs off the screen.
  const fit = async () => {
    if (!root) return;
    const r = root.getBoundingClientRect();
    await win.sizeFromBottom(r.width, r.height);
    await win.keepOnScreen();
  };
  onMount(() => {
    const ro = new ResizeObserver(() => void fit());
    if (root) ro.observe(root);
    onCleanup(() => ro.disconnect());
  });

  // Sprite: click toggles the deck, drag moves, right-click opens the menu.
  let press: { x: number; y: number } | null = null;
  const onDown = (e: PointerEvent) => {
    if (e.button === 0) press = { x: e.screenX, y: e.screenY };
  };
  const onMove = (e: PointerEvent) => {
    if (press && e.buttons & 1 && Math.abs(e.screenX - press.x) + Math.abs(e.screenY - press.y) >= 4) {
      press = null;
      void win.drag();
    }
  };
  const onUp = () => {
    if (press) setPinned(!pinned());
    press = null;
  };
  const menu = async (e: MouseEvent) => {
    e.preventDefault();
    const pets = (await call<PetInfo>("pet_init")).pets;
    await popupMenu([
      { text: t("pet.menu_open_bb"), action: () => void call("open_bb", { thread_id: null }) },
      { text: t("pet.menu_reset"), action: () => void call("pet_reset_position") },
      "-",
      ...pets.map((p) => ({
        text: p.name,
        checked: p.current,
        action: () => {
          void call("select_pet", { id: p.id }).then(() => react("waving", 3));
          pushNotice({ key: `hello:${p.id}`, kind: "info", title: t("pet.hello", { name: p.name }), subtitle: "", dismissible: true, opens_bb: false, thread_id: null }, 4);
        },
      })),
      "-",
      { text: t("pet.menu_hide"), action: () => void call("pet_hide") },
    ]);
  };

  const clickCard = (card: PetCard, extra: number) => {
    if (extra > 0 && !expanded()) return setPinned(true);
    if (card.opens_bb) void call("open_bb", { thread_id: card.thread_id });
    if (card.dismissible) dismiss(card.key);
  };

  const Card = (p: { card: PetCard; extra: number }) => (
    <div
      class="card"
      style={{ width: `${CARD_W}px`, padding: "8px 8px 8px 12px", "flex-direction": "row", "align-items": "flex-start", gap: "8px", cursor: "pointer" }}
      onClick={() => clickCard(p.card, p.extra)}
      title={p.card.title}
    >
      <span style={{ width: "8px", height: "8px", "border-radius": "4px", background: KIND_COLOR[p.card.kind], "margin-top": "6px", flex: "none" }} />
      <div class="col grow" style={{ gap: "0" }}>
        <span class="task-title ellipsis" style={{ "font-size": "13px" }}>{p.card.title.split(/\s+/).join(" ")}</span>
        <Show when={p.card.subtitle}>
          <span class="faint ellipsis">{p.card.subtitle}</span>
        </Show>
      </div>
      <Show
        when={p.extra > 0}
        fallback={
          <Show when={p.card.dismissible}>
            <Btn
              variant="icon"
              icon="x"
              onClick={(e) => {
                e.stopPropagation();
                dismiss(p.card.key);
              }}
            />
          </Show>
        }
      >
        <span class="faint mono" style={{ "align-self": "center" }}>+{p.extra}</span>
      </Show>
    </div>
  );

  return (
    <div
      ref={root}
      style={{ display: "inline-flex", "flex-direction": "column", "align-items": "flex-end", gap: "8px", padding: "4px", "min-width": `${CARD_W + 8}px` }}
      onMouseEnter={() => {
        clearTimeout(collapse);
        setHover(true);
      }}
      onMouseLeave={() => {
        collapse = window.setTimeout(() => setHover(false), 400);
      }}
    >
      <Show when={sheet()}>
        <canvas
          ref={canvas}
          width={sheet()!.w}
          height={sheet()!.h}
          style={{ cursor: "grab", width: `${sheet()!.w}px`, height: `${sheet()!.h}px` }}
          title={t("pet.tooltip", { name: info()?.pet?.name ?? "" })}
          onPointerDown={onDown}
          onPointerMove={onMove}
          onPointerUp={onUp}
          onContextMenu={(e) => void menu(e)}
        />
      </Show>
      <Show when={cards().length}>
        <Show
          when={expanded()}
          fallback={
            <div class="col" style={{ gap: "0", "align-items": "center" }}>
              <Card card={cards()[0]} extra={cards().length - 1} />
              <For each={[1, 2].filter((d) => d < cards().length)}>
                {(depth) => (
                  <div
                    style={{
                      width: `${CARD_W - 24 * depth}px`,
                      height: "4px",
                      background: "var(--surface)",
                      border: "1px solid var(--border-strong)",
                      "border-top": "none",
                      "border-radius": "0 0 6px 6px",
                    }}
                  />
                )}
              </For>
            </div>
          }
        >
          <For each={cards()}>{(c) => <Card card={c} extra={0} />}</For>
        </Show>
      </Show>
    </div>
  );
}
