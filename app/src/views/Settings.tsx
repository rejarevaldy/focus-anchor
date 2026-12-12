import { For, Show, createResource, createSignal, type JSX } from "solid-js";
import { call } from "../api";
import { t } from "../i18n";
import { Btn } from "../ui";

type SettingsView = {
  settings: Record<string, string>;
  pets: { id: string; name: string }[];
  pets_dir: string;
  version: string;
  windows: boolean;
};

export default function Settings() {
  const [view] = createResource(() => call<SettingsView>("settings_view"));
  const [draft, setDraft] = createSignal<Record<string, string>>({});
  const [status, setStatus] = createSignal("");
  const [update, setUpdate] = createSignal<{ text: string; version?: string } | null>(null);

  const get = (k: string) => draft()[k] ?? view()?.settings[k] ?? "";
  const set = (k: string, v: string) => {
    setDraft({ ...draft(), [k]: v });
    setStatus("");
  };
  const flag = (k: string) => ["1", "true", "yes", "on"].includes(get(k).toLowerCase());

  const save = async () => {
    const values = { ...draft() };
    for (const k of ["timebox_minutes", "max_active_today", "chat_detour_seconds", "entertainment_detour_seconds"]) {
      if (k in values) values[k] = String(Math.max(1, Math.round(Number(values[k]) || 1)));
    }
    await call("save_settings", { values });
    setDraft({});
    setStatus(t("settings.saved"));
  };

  const checkUpdate = async () => {
    try {
      const version = await call<string | null>("check_update");
      setUpdate(version ? { text: t("update.available", { v: version }), version } : { text: t("update.none") });
    } catch (e) {
      setUpdate({ text: t("update.failed", { err: String(e) }) });
    }
  };

  const Section = (p: { title: string; children: JSX.Element }) => (
    <>
      <h2 class="heading" style={{ "padding-top": "12px" }}>{p.title}</h2>
      <div class="form">{p.children}</div>
    </>
  );
  const Num = (p: { k: string; unit?: string; max: number }) => (
    <div class="row">
      <input class="input num" type="number" min="1" max={p.max} value={get(p.k)} onInput={(e) => set(p.k, e.currentTarget.value)} />
      <Show when={p.unit}>
        <span class="muted">{t(p.unit!).trim()}</span>
      </Show>
    </div>
  );
  const Check = (p: { k: string; label: string }) => (
    <label class="check full">
      <input type="checkbox" checked={flag(p.k)} onChange={(e) => set(p.k, e.currentTarget.checked ? "1" : "0")} />
      <span>{p.label}</span>
    </label>
  );
  const Text = (p: { k: string; placeholder?: string; narrow?: boolean }) => (
    <input
      class="input"
      style={p.narrow ? { width: "224px" } : undefined}
      placeholder={p.placeholder}
      value={get(p.k)}
      onInput={(e) => set(p.k, e.currentTarget.value)}
    />
  );

  return (
    <div class="scroll grow col" style={{ gap: "12px", "padding-right": "8px", "padding-bottom": "20px" }}>
      <Show when={view()}>
        <Section title={t("settings.section_focus")}>
          <label class="k">{t("settings.timebox")}</label>
          <Num k="timebox_minutes" unit="unit.minutes" max={240} />
          <label class="k">{t("settings.max_active")}</label>
          <Num k="max_active_today" max={20} />
        </Section>

        <Section title={t("settings.section_guard")}>
          <Check k="guard_enabled" label={t("settings.guard_enabled")} />
          <label class="k">{t("settings.chat_sec")}</label>
          <Num k="chat_detour_seconds" unit="unit.seconds" max={3600} />
          <label class="k">{t("settings.ent_sec")}</label>
          <Num k="entertainment_detour_seconds" unit="unit.seconds" max={3600} />
          <label class="k">{t("settings.chat_kw")}</label>
          <Text k="chat_keywords" />
          <label class="k">{t("settings.ent_kw")}</label>
          <Text k="entertainment_keywords" />
          <span />
          <span class="faint">{t("settings.kw_hint")}</span>
        </Section>

        <Section title={t("settings.section_companion")}>
          <Check k="pet_enabled" label={t("settings.pet_enabled")} />
          <Check k="bb_monitor_enabled" label={t("settings.bb_enabled")} />
          <label class="k">{t("settings.pet")}</label>
          <Show
            when={view()!.pets.length}
            fallback={<span class="muted wrap">{t("settings.no_pets", { path: view()!.pets_dir })}</span>}
          >
            <select class="select" value={get("pet_id")} onChange={(e) => set("pet_id", e.currentTarget.value)} style={{ "justify-self": "start" }}>
              <For each={view()!.pets}>{(p) => <option value={p.id}>{p.name}</option>}</For>
            </select>
          </Show>
        </Section>

        <Section title={t("settings.section_general")}>
          <label class="k">{t("settings.language")}</label>
          <select class="select" value={get("language") || "auto"} onChange={(e) => set("language", e.currentTarget.value)} style={{ "justify-self": "start" }}>
            <option value="auto">{t("settings.lang_auto")}</option>
            <option value="en">English</option>
            <option value="id">Bahasa Indonesia</option>
          </select>
          <Show when={view()!.windows}>
            <label class="k">{t("settings.hotkey")}</label>
            <Text k="capture_hotkey" placeholder="Ctrl+Alt+T" narrow />
            <span />
            <span class="faint">{t("settings.hotkey_hint")}</span>
            <Check k="autostart" label={t("settings.autostart")} />
          </Show>
        </Section>

        <div class="row" style={{ "padding-top": "8px" }}>
          <Btn variant="primary" icon="check" label={t("settings.save")} onClick={() => void save()} />
          <span class="status">{status()}</span>
        </div>

        <Section title={t("settings.section_app")}>
          <span class="muted">{t("settings.version", { v: view()!.version })}</span>
          <div class="row">
            <Btn icon="download" label={t("settings.check_update")} onClick={() => void checkUpdate()} />
            <Show when={update()?.version}>
              <Btn
                variant="primary"
                label={t("update.install")}
                onClick={() => {
                  setUpdate({ text: t("update.installing") });
                  void call("install_update").catch((e) => setUpdate({ text: t("update.failed", { err: String(e) }) }));
                }}
              />
            </Show>
          </div>
          <Show when={update()}>
            <span />
            <span class="status wrap">{update()!.text}</span>
          </Show>
        </Section>
      </Show>
    </div>
  );
}
