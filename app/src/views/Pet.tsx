import { Show,createSignal,onCleanup,onMount } from "solid-js";
import { call,on,popupMenu,win,type HudView } from "../api";
import { Btn,Icon } from "../ui";
import { type PetInfo,type Session,type Sheet,loadSheet,drawFrame } from "../companion";
import { ThreadRows } from "./Activity";
export default function Pet(){
 const [info,setInfo]=createSignal<PetInfo|null>(null),[sheet,setSheet]=createSignal<Sheet|null>(null),[hud,setHud]=createSignal<HudView|null>(null),[sessions,setSessions]=createSignal<Session[]>([]),[expanded,setExpanded]=createSignal(false),[error,setError]=createSignal("");
 let root:HTMLDivElement|undefined,canvas:HTMLCanvasElement|undefined,frame=0,request=0,disposed=false,lastState="",lastSheet:Sheet|null=null;
 const stops:(()=>void)[]=[];
 const open=(kind:string,params:Record<string,string>={})=>call("open_window",{kind,params});
 const active=()=>sessions().filter(s=>s.status==="running"||s.status==="waiting").length;
 const load=async()=>{
  const ticket=++request;
  try{
   const data=await call<PetInfo&{size?:number}>("pet_init");
   const next=data.pet?await loadSheet(data.pet,Math.max(48,Math.min(128,data.size??72))):null;
   if(disposed||ticket!==request){next?.image.close();return;}
   sheet()?.image.close();setInfo(data);setSheet(next);setError("");frame=0;
  }catch(e){if(!disposed&&ticket===request){sheet()?.image.close();setSheet(null);setError(String(e));}}
 };
 const subscribe=async<T,>(event:string,handler:(value:T)=>void)=>{const stop=await on<T>(event,handler);if(disposed)stop();else stops.push(stop);};
 const keydown=(event:KeyboardEvent)=>{if(event.key==="Escape")setExpanded(false);};
 onCleanup(()=>{disposed=true;request++;stops.forEach(stop=>stop());sheet()?.image.close();window.removeEventListener("keydown",keydown);});
 onMount(async()=>{
  window.addEventListener("keydown",keydown);
  const observer=new ResizeObserver(()=>{if(root)void win.sizeFromBottom(root.getBoundingClientRect().width,root.getBoundingClientRect().height).then(()=>win.keepOnScreen());});
  if(root)observer.observe(root);stops.push(()=>observer.disconnect());
  const reduced=window.matchMedia("(prefers-reduced-motion: reduce)");
  const timer=window.setInterval(()=>{
   const current=sheet();if(!current||!canvas)return;
   const state=sessions().some(s=>s.status==="waiting")?"waiting":sessions().some(s=>s.status==="error")?"failed":active()?"running":"idle";
   if(current!==lastSheet||state!==lastState)frame=0;
   if(current===lastSheet&&state===lastState&&current.frames.idle.length===1&&current.rows.running===current.rows.idle)return;
   if(!reduced.matches||current!==lastSheet||state!==lastState)drawFrame(canvas,current,state,reduced.matches?0:frame++);
   lastState=state;lastSheet=current;
  },160);stops.push(()=>clearInterval(timer));
  await Promise.all([load(),call<HudView>("hud_view").then(setHud),call<Session[]>("activity_sessions").then(setSessions),subscribe<HudView>("fa://hud",setHud),subscribe<Session[]>("fa://activity",setSessions),subscribe<{type:string}>("fa://pet",event=>{if(event.type==="reload")void load();})]);
  if(!disposed)await win.show(false);
 });
 let press:{x:number;y:number}|null=null,dragged=false;
 const down=(event:PointerEvent)=>{if(event.button===0&&!(event.target as HTMLElement).closest("button")){dragged=false;press={x:event.screenX,y:event.screenY};}};
 const move=(event:PointerEvent)=>{if(press&&event.buttons&1&&Math.abs(event.screenX-press.x)+Math.abs(event.screenY-press.y)>4){press=null;dragged=true;void win.drag();}};
 const menu=async(event:MouseEvent)=>{event.preventDefault();await popupMenu([
  {text:"Choose pet…",action:()=>void open("pets")},
  {text:"Activity",action:()=>void open("activity")},
  {text:"Tasks",action:()=>void open("queue")},
  "-",{text:"Interrupt task",action:()=>void open("capture",{sela:"1"})},
  {text:"Back to work",action:()=>void call("return_to_work")},
  "-",...[56,72,96].map((size,index)=>({text:["Small","Medium","Large"][index],action:()=>void call("save_settings",{values:{pet_size:String(size)}}).then(load)})),
  "-",{text:"Hide companion",action:()=>void call("pet_hide")},
 ]);};
 return <div ref={root} class="pet-companion" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}} onContextMenu={event=>void menu(event)}>
  <Show when={sheet()}>{current=><canvas ref={canvas} width={current().width} height={current().height} class="companion-sprite" title={`${info()?.pet?.name??"Pet"} · drag to move`} onClick={()=>{if(!dragged)void open("pets");}}/>}</Show>
  <div class="panel companion-controls">
   <Show when={hud()?.task}><div class="row"><span class="thread-title ellipsis grow">#1 {hud()!.task!.title}</span><span class="mono faint">{hud()!.timer}</span></div><Show when={hud()!.task!.next_step}><div class="faint ellipsis">{hud()!.task!.next_step}</div></Show></Show>
   <div class="row tight"><Show when={hud()?.task} fallback={<span class="companion-name grow">Anchor</span>}><Btn label={hud()?.focus_running?"Pause":"Start"} variant="primary" onClick={()=>void call("toggle_focus")}/><Btn label="Done" variant="ghost" onClick={()=>void call("complete_active")}/><span class="spacer"/></Show>
    <Btn icon="smile" variant="icon" title="Choose pet" onClick={()=>void open("pets")}/><Btn icon="list" variant="icon" title="Tasks" onClick={()=>void open("queue")}/>
    <button type="button" class="btn icon with-count" title="Activity" aria-label="Activity" aria-expanded={expanded()} aria-controls="activity-tray" onClick={()=>setExpanded(!expanded())}><Icon name="bell"/><Show when={active()}><span class="count">{active()}</span></Show></button>
    <Btn icon="more" variant="icon" title="More" onClick={event=>void menu(event)}/>
   </div>
  </div>
  <Show when={expanded()}><section id="activity-tray" class="panel companion-tray" aria-label="Activity"><ThreadRows sessions={sessions().slice(0,5)}/><div class="row tray-footer"><Btn label="View all" variant="ghost" onClick={()=>{setExpanded(false);void open("activity");}}/><span class="spacer"/><Btn icon="chevron-up" variant="icon" title="Collapse activity" onClick={()=>setExpanded(false)}/></div></section></Show>
  <Show when={error()}><div class="panel companion-error" role="alert">Unable to load the selected pet. <button type="button" class="btn link" onClick={()=>void open("pets")}>Choose another</button></div></Show>
 </div>;
}
