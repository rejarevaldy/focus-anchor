import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { Dynamic } from "solid-js/web";
import { call,on,win } from "../api";
import { Btn,useEscape } from "../ui";
import { type Session,statusLabel } from "../companion";
import bb from "../assets/providers/bb.png";
import codex from "../assets/providers/codex.webp";
import claude from "../assets/providers/claude.png";
const icons:Record<string,string>={BB:bb,Codex:codex,Claude:claude};
export function ThreadRows(props:{sessions:Session[]}){
 return <div class="thread-rows"><For each={props.sessions} fallback={<div class="faint activity-empty">No recent activity</div>}>{session=>
  <Dynamic component={session.source==="BB"?"button":"div"} class="thread-row" type={session.source==="BB"?"button":undefined} title={`${session.source}: ${session.title}`} onClick={session.source==="BB"?()=>void call("open_bb",{thread_id:session.id}):undefined}>
   <img class="provider-icon" src={icons[session.source]} alt={session.source} width="16" height="16"/>
   <div class="col grow" style={{gap:"2px"}}><span class="ellipsis thread-title">{session.title}</span><span class="faint ellipsis">{statusLabel(session.status)}{session.action?` · ${session.action}`:""}</span></div>
   <span class={`activity-dot ${session.status}`} aria-label={statusLabel(session.status)}/>
  </Dynamic>
 }</For></div>;
}
export default function Activity(){
 const [sessions,setSessions]=createSignal<Session[]>([]),[query,setQuery]=createSignal(""),[source,setSource]=createSignal("all");
 let dispose:(()=>void)|undefined;let gone=false;onCleanup(()=>{gone=true;dispose?.();});
 onMount(async()=>{setSessions(await call<Session[]>("activity_sessions"));const stop=await on<Session[]>("fa://activity",setSessions);if(gone)stop();else dispose=stop;await win.show();});
 useEscape(()=>void win.close());
 const visible=()=>sessions().filter(s=>(source()==="all"||source()===s.source)&&`${s.title} ${s.action}`.toLowerCase().includes(query().toLowerCase()));
 return <div class="panel dialog activity-page"><div class="row" data-tauri-drag-region><h1 class="title grow" data-tauri-drag-region>Activity</h1><Btn icon="x" variant="icon" title="Close" onClick={()=>void win.close()}/></div>
  <div class="row"><input class="input grow" type="search" aria-label="Search threads" placeholder="Search threads" value={query()} onInput={e=>setQuery(e.currentTarget.value)}/><select class="select activity-source" aria-label="Source" value={source()} onChange={e=>setSource(e.currentTarget.value)}><option value="all">All sources</option><option>BB</option><option>Codex</option><option>Claude</option></select></div>
  <div class="scroll grow"><Show when={visible().length} fallback={<p class="faint">{sessions().length?"No matching threads":"No recent activity"}</p>}><ThreadRows sessions={visible()}/></Show></div>
 </div>;
}
