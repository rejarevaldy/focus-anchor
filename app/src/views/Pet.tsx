import { For,Show,createEffect,createSignal,onCleanup,onMount } from "solid-js";
import { call,on,popupMenu,win,type HudView,type QueueView } from "../api";
import { Btn,Icon,useNavigationShortcuts } from "../ui";
import { type PetInfo,type Session,type Sheet,loadSheet,drawFrame,frameDuration,animationLabel } from "../companion";
import { ProviderIcon,ThreadRows } from "./Activity";
export default function Pet(){
 const [info,setInfo]=createSignal<PetInfo|null>(null),[sheet,setSheet]=createSignal<Sheet|null>(null),[hud,setHud]=createSignal<HudView|null>(null),[sessions,setSessions]=createSignal<Session[]>([]),[expanded,setExpanded]=createSignal(false),[error,setError]=createSignal("");
 let root:HTMLDivElement|undefined,canvas:HTMLCanvasElement|undefined,frame=0,request=0,disposed=false,lastState="",lastSheet:Sheet|null=null,lastFrameAt=0,movingUntil=0,movingState="idle";
 const [mode,setMode]=createSignal("focus"),[queue,setQueue]=createSignal<QueueView|null>(null),[date,setDate]=createSignal(new Date());
 const refreshQueue=()=>call<QueueView>("queue_view").then(setQueue);
 const [panelWidth,setPanelWidth]=createSignal(340);
 const settings=()=>call<{settings:Record<string,string>}>("settings_view").then(data=>{setMode(data.settings.companion_mode==="tasks"?"tasks":"focus");setPanelWidth(Math.max(280,Math.min(440,Number(data.settings.companion_width)||340)));});

 const [tasksExpanded,setTasksExpanded]=createSignal(localStorage.getItem("anchor-tasks-expanded")==="1");
 const toggleTasks=()=>{const show=!tasksExpanded();if(show)setControlsOpen(true);setTasksExpanded(show);localStorage.setItem("anchor-tasks-expanded",show?"1":"0");if(show)setExpanded(false);};
 const [controlsOpen,setControlsOpen]=createSignal(false);
 const [confirmDelete,setConfirmDelete]=createSignal<number|null>(null);
 const stops:(()=>void)[]=[];
 const open=(kind:string,params:Record<string,string>={})=>call("open_window",{kind,params});
 const taskMenu=async(id:number)=>{await popupMenu([
  {text:hud()?.progress_task?.id===id?"Clear in progress":"Mark in progress",action:()=>void call("set_task_progress",{id:hud()?.progress_task?.id===id?null:id}).then(async()=>setHud(await call<HudView>("hud_view")))},
  {text:"Done",action:()=>void call("complete_task",{id}).then(refreshQueue)},
  {text:"Edit",action:()=>void open("edit",{task_id:String(id)})},

  {text:"Subtasks",action:()=>void open("subtasks",{task_id:String(id)})},
  {text:"Move to Inbox",action:()=>void call("queue_op",{op:"bucket",id,arg:"inbox"}).then(refreshQueue)},
  "-",{text:"Delete task…",action:()=>setConfirmDelete(id)},
 ]);};
 const compact=()=>mode()==="tasks"&&sheet()!==null;
 let wasCompact=false;
 createEffect(()=>{
  const active=compact();
  if(active&&!wasCompact){setControlsOpen(false);setTasksExpanded(false);setExpanded(false);localStorage.setItem("anchor-tasks-expanded","0");}
  wasCompact=active;
 });
 const petOnly=()=>compact()&&!controlsOpen()&&!live().length&&!hud()?.progress_task&&!tasksExpanded()&&!expanded()&&!error();
 const live=()=>sessions().filter(s=>s.status==="running"||s.status==="waiting");
 const active=()=>live().length;
 const toggleActivity=()=>{const show=!expanded();setExpanded(show);if(show){setControlsOpen(true);setTasksExpanded(false);localStorage.setItem("anchor-tasks-expanded","0");}};
 const load=async()=>{
  const ticket=++request;
  try{
   const data=await call<PetInfo&{size?:number}>("pet_init");
   const next=data.pet?await loadSheet(data.pet,Math.max(48,Math.min(128,data.size??48))):null;
   if(disposed||ticket!==request){next?.image.close();return;}
   sheet()?.image.close();setInfo(data);setSheet(next);setError("");frame=0;
  }catch(e){if(!disposed&&ticket===request){sheet()?.image.close();setSheet(null);setError(String(e));}}
 };
 const subscribe=async<T,>(event:string,handler:(value:T)=>void)=>{const stop=await on<T>(event,handler);if(disposed)stop();else stops.push(stop);};
 useNavigationShortcuts({capture:()=>void open("capture"),tasks:()=>{if(mode()==="tasks")toggleTasks();else void open("queue",{tab:"today"});},activity:toggleActivity,calendar:()=>void open("calendar"),settings:()=>void open("queue",{tab:"settings"})});
 const keydown=(event:KeyboardEvent)=>{if(event.key==="Escape"){setControlsOpen(false);setExpanded(false);setTasksExpanded(false);localStorage.setItem("anchor-tasks-expanded","0");}};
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
  {text:"Settings",action:()=>void open("queue",{tab:"settings"})},
  {text:"Choose pet…",action:()=>void open("pets")},
  {text:"Activity",action:()=>void open("activity")},
  {text:"Tasks",action:()=>void open("queue",{tab:"today"})},
  ...(mode()==="focus"?["-" as const,{text:"Interrupt task",action:()=>void open("capture",{sela:"1"})},{text:"Back to work",action:()=>void call("return_to_work")}]:[]),
  "-",...[48,64,80].map((size,index)=>({text:["Small","Medium","Large"][index],action:()=>void call("save_settings",{values:{pet_size:String(size)}}).then(load)})),
  "-",{text:"Hide companion",action:()=>void call("pet_hide")},
 ]);};
 const TaskTray=()=>(<Show when={mode()==="tasks"&&tasksExpanded()}><div id="task-tray" class="companion-tasks"><div class="field-label">Today · {queue()?.today.length??0}</div><Show when={queue()?.today.length} fallback={<div class="field-help">No tasks yet. Use Add task to get started.</div>}><For each={queue()?.today.slice(0,3)}>{task=><div class="compact-task" onContextMenu={event=>{event.preventDefault();event.stopPropagation();void taskMenu(task.id);}}><div class="ellipsis grow" title={task.title}>{task.title}</div><Show when={confirmDelete()!==task.id} fallback={<div class="row"><span class="faint grow">Delete this task?</span><Btn label="Cancel" variant="ghost" onClick={()=>setConfirmDelete(null)}/><Btn label="Delete" tone="danger" onClick={()=>void call("queue_op",{op:"delete",id:task.id}).then(()=>{setConfirmDelete(null);void refreshQueue();})}/></div>}><div class="row task-row-actions"><Btn icon="check" label="Done" title="Mark task done" onClick={()=>void call("complete_task",{id:task.id}).then(refreshQueue)}/><Btn icon="pencil" title="Edit task" variant="icon" onClick={()=>void open("edit",{task_id:String(task.id)})}/><Btn icon="more" variant="icon" title="More task actions" onClick={()=>void taskMenu(task.id)}/></div></Show></div>}</For></Show><div class="row tray-footer"><Btn label="All tasks" variant="ghost" onClick={()=>void open("queue",{tab:"today"})}/><span class="spacer"/><Btn icon="chevron-up" variant="icon" title="Hide task list" onClick={toggleTasks}/></div></div></Show>);
 return <div ref={root} class="pet-companion" style={{width:petOnly()?"max-content":`${panelWidth()}px`}} onContextMenu={event=>void menu(event)}>
  <Show when={!compact()||controlsOpen()||live().length>0||hud()?.progress_task||error()||sheet()}><div class="companion-panel" classList={{"pet-only":petOnly()}}><div class="companion-head">
  <Show when={sheet()}>{current=><canvas ref={canvas} width={current().width} height={current().height} class="companion-sprite" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}} title={`${info()?.pet?.name??"Pet"} · ${animationLabel(hud()?.pet_animation??"idle")} · click for controls · drag to move`} onClick={event=>{if(!dragged){if(!compact()){void menu(event);return;}setControlsOpen(!controlsOpen());if(!controlsOpen()){setTasksExpanded(false);setExpanded(false);localStorage.setItem("anchor-tasks-expanded","0");}}}}/>}</Show>
<div class="companion-head-content">
  <Show when={mode()==="tasks"&&hud()?.progress_task}><div class="panel companion-progress"><span class="progress-label">● In progress</span><span class="ellipsis grow" title={hud()!.progress_task!.title}>{hud()!.progress_task!.title}</span><Btn icon="check" variant="icon" title="Complete in-progress task" onClick={()=>void call("complete_task",{id:hud()!.progress_task!.id}).then(refreshQueue)}/></div></Show>
  <Show when={!compact()||controlsOpen()}><div class="panel companion-controls" classList={{"pet-mini":compact()}}><Show when={!compact()}><div class="companion-drag" title="Drag this header to move Anchor" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}}><span class="drag-grip" role="img" aria-label="Drag to move" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}}>⠿</span><span class="companion-name">Anchor</span><span class="spacer"/><time>{date().toLocaleDateString("en-GB",{weekday:"short",day:"2-digit",month:"short"})}</time><Btn icon="more" variant="icon" title="More options" onClick={event=>void menu(event)}/></div></Show>
   <Show when={mode()==="focus"&&hud()?.task}><div class="thread-title ellipsis" title={hud()!.task!.title}>#1 {hud()!.task!.title}</div><Show when={hud()!.task!.next_step}><div class="faint ellipsis">{hud()!.task!.next_step}</div></Show><div class="row"><Btn icon={hud()?.focus_running?"pause":"play"} variant="primary" label={hud()?.focus_running?"Pause":"Start"} onClick={()=>void call("toggle_focus")}/><Btn icon="check" label="Done" title="Mark task done" onClick={()=>void call("complete_active")}/><span class="spacer"/><span class="mono faint">{hud()!.timer}</span></div></Show>
   <div class="row tight"><Show when={compact()}><span class="drag-grip" role="img" aria-label="Drag to move" title="Drag to move Anchor" onPointerDown={down} onPointerMove={move} onPointerUp={()=>{press=null;}}>⠿</span><time class="faint">{date().toLocaleDateString("en-GB",{day:"2-digit",month:"short"})}</time></Show><Btn icon="plus" label={compact()?undefined:"Add task"} variant={compact()?"icon":undefined} title="Add task · Ctrl+N" onClick={()=>void open("capture")}/><Btn icon="list" label={compact()?"Tasks":`Tasks ${queue()?.today.length??0}`} title={mode()==="tasks"?(tasksExpanded()?"Hide task list":"Show task list"):"Open task manager"} expanded={mode()==="tasks"?tasksExpanded():undefined} controls="task-tray" onClick={()=>{if(mode()==="tasks")toggleTasks();else void open("queue",{tab:"today"});}}/><button type="button" class="btn ghost with-count" title="Agent activity · Ctrl+2" aria-label="Activity" aria-expanded={expanded()} aria-controls="activity-tray" onClick={toggleActivity}><Icon name="bell"/><span>Activity</span><Show when={active()&&!compact()}><span class="count">{active()}</span></Show></button><Show when={compact()}><Btn icon="settings" variant="icon" title="Settings · Ctrl+," onClick={()=>void open("queue",{tab:"settings"})}/></Show></div>
   <Show when={!compact()}><TaskTray/></Show>
  </div></Show>
  <Show when={!expanded()&&live()[0]}>{session=><button type="button" class="live-agent" title={`${session().source} · ${session().title} · click for Activity`} onClick={toggleActivity}><ProviderIcon source={session().source}/><span class="ellipsis grow">{session().status==="waiting"?"Needs input":"Working"} · {session().title}</span><Show when={live().length>1}><span>+{live().length-1}</span></Show></button>}</Show>
</div></div>
  <Show when={compact()&&tasksExpanded()}><div class="panel companion-tray"><TaskTray/></div></Show>
  <Show when={expanded()}><section id="activity-tray" class="panel companion-tray" aria-label="Agent activity"><div class="tray-heading">Active agents · {active()}</div><ThreadRows sessions={live().slice(0,3)}/><div class="row tray-footer"><Btn label="All activity" variant="ghost" onClick={()=>{setExpanded(false);void open("activity");}}/><span class="spacer"/><Btn icon="chevron-up" variant="icon" title="Collapse activity" onClick={()=>setExpanded(false)}/></div></section></Show>
  <Show when={error()}><div class="panel companion-error" role="alert">Unable to load the selected pet. <button type="button" class="btn link" onClick={()=>void open("pets")}>Choose another</button></div></Show>
 </div></Show>
 </div>;
}
