import { For,Show,createSignal,onCleanup,onMount } from "solid-js";
import { call,on,popupMenu,win,type HudView,type QueueView } from "../api";
import { Btn,Icon } from "../ui";
import { type PetInfo,type Session,type Sheet,loadSheet,drawFrame,frameDuration,animationLabel } from "../companion";
import { ThreadRows } from "./Activity";
export default function Pet(){
 const [info,setInfo]=createSignal<PetInfo|null>(null),[sheet,setSheet]=createSignal<Sheet|null>(null),[hud,setHud]=createSignal<HudView|null>(null),[sessions,setSessions]=createSignal<Session[]>([]),[expanded,setExpanded]=createSignal(false),[error,setError]=createSignal("");
 let root:HTMLDivElement|undefined,canvas:HTMLCanvasElement|undefined,frame=0,request=0,disposed=false,lastState="",lastSheet:Sheet|null=null,lastFrameAt=0,movingUntil=0,movingState="idle";
 const [mode,setMode]=createSignal("focus"),[queue,setQueue]=createSignal<QueueView|null>(null),[date,setDate]=createSignal(new Date());
 const refreshQueue=()=>call<QueueView>("queue_view").then(setQueue);
 const settings=()=>call<{settings:Record<string,string>}>("settings_view").then(data=>setMode(data.settings.companion_mode==="tasks"?"tasks":"focus"));
 const changeMode=async(value:string)=>{await call("save_settings",{values:{companion_mode:value}});setMode(value);if(value==="tasks")void refreshQueue();};
 const [confirmDelete,setConfirmDelete]=createSignal<number|null>(null);
 const stops:(()=>void)[]=[];
 const open=(kind:string,params:Record<string,string>={})=>call("open_window",{kind,params});
 const taskMenu=async(id:number)=>{await popupMenu([
  {text:"Start focus",action:()=>{void (async()=>{await call("queue_op",{op:"top",id});await changeMode("focus");await call("toggle_focus");setHud(await call<HudView>("hud_view"));})();}},
  {text:"Subtasks",action:()=>void open("subtasks",{task_id:String(id)})},
  {text:"Move to Inbox",action:()=>void call("queue_op",{op:"bucket",id,arg:"inbox"}).then(refreshQueue)},
  "-",{text:"Delete task…",action:()=>setConfirmDelete(id)},
 ]);};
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
  let previousX:number|undefined;
  const stopMoving=await win.onMove(position=>{if(previousX!==undefined&&Math.abs(position.x-previousX)>1){movingState=position.x>previousX?"running-right":"running-left";movingUntil=performance.now()+350;}previousX=position.x;});
  if(disposed){stopMoving();return;}stops.push(stopMoving);
  const reduced=window.matchMedia("(prefers-reduced-motion: reduce)");
  const clock=window.setInterval(()=>setDate(new Date()),60000);stops.push(()=>clearInterval(clock));
  const timer=window.setInterval(()=>{
   const current=sheet();if(!current||!canvas)return;
   const state=performance.now()<movingUntil?movingState:hud()?.pet_animation??(hud()?.focus_running?"running":sessions().some(s=>s.status==="waiting")?"waiting":sessions().some(s=>s.status==="error")?"failed":active()?"running":"idle");
   const changed=current!==lastSheet||state!==lastState;
   const key=current.frames[state]?.length?state:"idle",count=current.frames[key].length;
   if(changed){frame=0;lastFrameAt=performance.now();}
   else {
    if(reduced.matches||count===1||performance.now()-lastFrameAt<frameDuration(state,frame,count))return;
    lastFrameAt+=frameDuration(state,frame,count);frame=(frame+1)%count;
    if(performance.now()-lastFrameAt>500)lastFrameAt=performance.now();
   }
   drawFrame(canvas,current,state,frame);lastState=state;lastSheet=current;
  },50);stops.push(()=>clearInterval(timer));
  await Promise.all([settings(),refreshQueue(),subscribe("fa://changed",()=>{void refreshQueue();void settings();}),load(),call<HudView>("hud_view").then(setHud),call<Session[]>("activity_sessions").then(setSessions),subscribe<HudView>("fa://hud",setHud),subscribe<Session[]>("fa://activity",setSessions),subscribe<{type:string}>("fa://pet",event=>{if(event.type==="reload")void load();})]);
  if(!disposed)await win.show(false);
 });
 let press:{x:number;y:number}|null=null,dragged=false;
 const down=(event:PointerEvent)=>{if(event.button===0&&!(event.target as HTMLElement).closest("button,select,input,a")){dragged=false;press={x:event.screenX,y:event.screenY};}};
 const move=(event:PointerEvent)=>{if(press&&event.buttons&1&&Math.abs(event.screenX-press.x)+Math.abs(event.screenY-press.y)>4){press=null;dragged=true;void win.drag();}};
 const menu=async(event:MouseEvent)=>{event.preventDefault();await popupMenu([
  {text:"Add task",action:()=>void open("capture")},
  {text:"Calendar",action:()=>void open("calendar")},
  {text:"Choose pet…",action:()=>void open("pets")},
  {text:"Activity",action:()=>void open("activity")},
  {text:"Tasks",action:()=>void open("queue")},
  "-",{text:"Interrupt task",action:()=>void open("capture",{sela:"1"})},
  {text:"Back to work",action:()=>void call("return_to_work")},
  "-",...[56,72,96].map((size,index)=>({text:["Small","Medium","Large"][index],action:()=>void call("save_settings",{values:{pet_size:String(size)}}).then(load)})),
  "-",{text:"Hide companion",action:()=>void call("pet_hide")},
 ]);};
 return <div ref={root} class="pet-companion" onContextMenu={event=>void menu(event)}>
  <Show when={sheet()}>{current=><canvas ref={canvas} width={current().width} height={current().height} class="companion-sprite" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}} title={`${info()?.pet?.name??"Pet"} · ${animationLabel(hud()?.pet_animation??"idle")} · drag to move`} onClick={event=>{if(!dragged)void menu(event);}}/>}</Show>
  <div class="panel companion-controls"><div class="companion-drag" title="Drag the pet or this header to move"><span class="drag-grip" role="img" aria-label="Drag to move" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}}>⠿</span><select aria-label="Companion mode" value={mode()} onChange={event=>void changeMode(event.currentTarget.value)}><option value="focus">Focus timer</option><option value="tasks">Task list</option></select><span class="spacer"/><time>{date().toLocaleDateString("en-GB",{weekday:"short",day:"2-digit",month:"short"})}</time><Btn icon="more" variant="icon" title="More options" onClick={event=>void menu(event)}/></div>
   <Show when={mode()==="focus"&&hud()?.task}><div class="thread-title ellipsis" title={hud()!.task!.title}>#1 {hud()!.task!.title}</div><Show when={hud()!.task!.next_step}><div class="faint ellipsis">{hud()!.task!.next_step}</div></Show><div class="row"><Btn icon={hud()?.focus_running?"pause":"play"} variant="primary" label={hud()?.focus_running?"Pause":"Start"} onClick={()=>void call("toggle_focus")}/><Btn icon="check" label="Done" title="Mark task done" onClick={()=>void call("complete_active")}/><span class="spacer"/><span class="mono faint">{hud()!.timer}</span></div></Show>
   <div class="row tight"><Btn icon="plus" label="Add task" onClick={()=>void open("capture")}/><Btn icon="list" label="Tasks" title="Open your task list" onClick={()=>void open("queue")}/><button type="button" class="btn ghost with-count" title="Agent activity" aria-label="Activity" aria-expanded={expanded()} aria-controls="activity-tray" onClick={()=>setExpanded(!expanded())}><Icon name="bell"/><span>Activity</span><Show when={active()}><span class="count">{active()}</span></Show></button></div>
   <Show when={mode()==="tasks"}><div class="companion-tasks"><div class="field-label">Today · {queue()?.today.length??0}</div><Show when={queue()?.today.length} fallback={<div class="field-help">No tasks yet. Use Add task to get started.</div>}><For each={queue()?.today.slice(0,3)}>{task=><div class="compact-task"><div class="ellipsis" title={task.title}>{task.title}</div><Show when={confirmDelete()!==task.id} fallback={<div class="row"><span class="faint grow">Delete this task?</span><Btn label="Cancel" variant="ghost" onClick={()=>setConfirmDelete(null)}/><Btn label="Delete" tone="danger" onClick={()=>void call("queue_op",{op:"delete",id:task.id}).then(()=>{setConfirmDelete(null);void refreshQueue();})}/></div>}><div class="row"><Btn icon="check" label="Done" title="Mark task done" onClick={()=>void call("complete_task",{id:task.id}).then(refreshQueue)}/><Btn icon="pencil" label="Edit" variant="ghost" onClick={()=>void open("edit",{task_id:String(task.id)})}/><span class="spacer"/><Btn icon="more" variant="icon" title="More task actions" onClick={()=>void taskMenu(task.id)}/></div></Show></div>}</For></Show></div></Show>
  </div>
  <Show when={expanded()}><section id="activity-tray" class="panel companion-tray" aria-label="Agent activity"><div class="tray-heading">Agent activity</div><ThreadRows sessions={sessions().slice(0,5)}/><div class="row tray-footer"><Btn label="All activity" variant="ghost" onClick={()=>{setExpanded(false);void open("activity");}}/><span class="spacer"/><Btn icon="chevron-up" variant="icon" title="Collapse activity" onClick={()=>setExpanded(false)}/></div></section></Show>
  <Show when={error()}><div class="panel companion-error" role="alert">Unable to load the selected pet. <button type="button" class="btn link" onClick={()=>void open("pets")}>Choose another</button></div></Show>
 </div>;
}
