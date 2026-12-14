import { Show, createResource, createSignal, onMount } from "solid-js";
import { call, win } from "../api";
import { Btn, Icon, Keys, autoGrow, useEscape, useFitWindow } from "../ui";
import TaskImages,{type TaskImage} from "./TaskImages";
import { localDate } from "./Calendar";

export default function Capture(props: { params: Record<string, string> }) {
  const [settings]=createResource(()=>call<{settings:Record<string,string>}>("settings_view"));
  const focusMode=()=>!!settings()&&settings()!.settings.companion_mode!=="tasks";
  const sela=()=>props.params.sela==="1"&&focusMode();
  const [title, setTitle] = createSignal("");
  const [kind, setKind] = createSignal("support");
  const [due, setDue] = createSignal("");
  const [date, setDate] = createSignal(props.params.date ?? localDate());
  const [step, setStep] = createSignal("");
  const [desc, setDesc] = createSignal("");
  const [inbox, setInbox] = createSignal(!sela() && (props.params.date??localDate()) > localDate());
  const [error, setError] = createSignal("");
  const [saving, setSaving] = createSignal(false);
  const [imageBusy,setImageBusy]=createSignal(false);
  const [images,setImages]=createSignal<TaskImage[]>([]);
  const [details, setDetails] = createSignal(false);
  let panel: HTMLDivElement | undefined;
  let titleInput: HTMLInputElement | undefined;
  let dueInput: HTMLInputElement | undefined;
  useFitWindow(() => panel, { width: 480, center: true });
  useEscape(() => { if (!saving()) void win.close(); });
  onMount(() => setTimeout(() => titleInput?.focus(), 30));

  const commit = async (asSela: boolean) => {
    if (saving()||imageBusy()) return;
    setError("");
    if (!title().trim()) {
      setError("Enter a task title to continue.");
      titleInput?.focus();
      return;
    }
    if (due() && !/^([01]\d|2[0-3]):[0-5]\d$/.test(due())) {
      setError("Enter the due time as HH:MM, for example 14:00.");
      setDetails(true);
      dueInput?.focus();
      return;
    }
    setSaving(true);
    try {
      await call("capture_task", {
        title: title().trim(), kind: kind(), next_step: step().trim(),
        due_time: due().trim(), description: desc().trim(),
        images:images(), as_sela: focusMode() && (asSela || sela()), to_inbox: inbox(), scheduled_date: date(),
      });
      await win.close();
    } catch (error) { setError(String(error)); }
    finally { setSaving(false); }
  };
  const onKey = (e: KeyboardEvent) => {
    const target = e.target as HTMLElement;
    if (e.key === "Enter" && (e.ctrlKey || (target.tagName === "INPUT" && (target as HTMLInputElement).type === "text"))) {
      e.preventDefault(); void commit(e.shiftKey);
    }
  };
  return (
    <div ref={panel} class="panel dialog task-editor" style={{ width: "480px" }} onKeyDown={onKey}>
      <div class="dialog-head task-intro">
        <Icon name={sela() ? "zap" : "list"} size={22}/>
        <div class="col"><span class="title">{sela() ? "Handle something urgent" : "What do you want to work on?"}</span>
          <span class="faint">{sela() ? "Your current task will wait until you finish this one." : "Keep it small. You can add details later."}</span></div>
      </div>
      <label class="form-field" for="task-title"><span class="field-label">Task title</span>
        <input ref={titleInput} id="task-title" class={`input large ${error() && !title().trim() ? "invalid" : ""}`} aria-invalid={!!error() && !title().trim()} aria-describedby={error() ? "task-error" : undefined} placeholder="e.g. Review the release checklist" value={title()} onInput={e => { setTitle(e.currentTarget.value); setError(""); }}/>
      </label>
      <div class={focusMode()?"form-columns":"col"}>
<Show when={focusMode()}>        <label class="form-field" for="task-type"><span class="field-label">Task size</span>
          <select id="task-type" class="select" value={kind()} onChange={e=>setKind(e.currentTarget.value)}><option value="support">Quick task</option><option value="major">Larger task</option></select>
          <span class="field-help">Quick win or a longer block of work.</span></label>
</Show>        <label class="form-field" for="task-queue"><span class="field-label">Add to</span>
          <select id="task-queue" class="select" value={inbox()?"inbox":"today"} disabled={sela()} onChange={e=>setInbox(e.currentTarget.value==="inbox")}><option value="today">Today</option><option value="inbox">Inbox · later</option></select>
          <span class="field-help">Today to work on it; Inbox to save for later.</span></label>
      </div>
      <label class="form-field" for="task-date"><span class="field-label">Scheduled date</span>
        <div class="row"><input id="task-date" class="input" type="date" value={date()} onInput={e=>{setDate(e.currentTarget.value);if(!sela()&&e.currentTarget.value>localDate())setInbox(true);}}/><Btn label="Today" onClick={()=>setDate(localDate())}/></div>
        <span class="field-help">Future tasks go to Inbox and appear on your calendar.</span></label>
      <details class="form-details" open={details()} onToggle={e=>setDetails(e.currentTarget.open)}>
        <summary>More details <span class="faint">· optional</span></summary>
        <div class="col">
          <label class="form-field" for="task-step"><span class="field-label">Next step</span><input id="task-step" class="input" placeholder="e.g. Open the checklist and review the first item" value={step()} onInput={e=>setStep(e.currentTarget.value)}/><span class="field-help">A small action to help you get started.</span></label>
          <label class="form-field" for="task-due"><span class="field-label">Due time</span><input ref={dueInput} id="task-due" class="input" type="time" value={due()} onInput={e=>setDue(e.currentTarget.value)}/><span class="field-help">Optional, in 24-hour format.</span></label>
          <label class="form-field" for="task-notes"><span class="field-label">Notes</span><textarea id="task-notes" ref={el=>autoGrow(el,68,140)} class="textarea" value={desc()} onInput={e=>setDesc(e.currentTarget.value)}/></label>
        </div>
      </details>
      <TaskImages images={images()} onChange={setImages} disabled={saving()} onBusyChange={setImageBusy}/>
      <Show when={error()}><div id="task-error" class="form-error" role="alert">{error()}</div></Show>
      <div class="dialog-foot"><span class="spacer"/><Btn variant="ghost" label="Cancel" disabled={saving()} onClick={()=>void win.close()}/><Btn variant="primary" icon={sela()?"play":"plus"} disabled={saving()||imageBusy()} label={saving()?"Saving…":sela()?"Start task":"Add task"} onClick={()=>void commit(sela())}/></div>
      <Keys items={[["Enter",sela()?"Start":"Add task"],["Esc","Cancel"]]}/>
    </div>
  );
}
