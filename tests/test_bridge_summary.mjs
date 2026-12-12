import assert from 'node:assert/strict';
import plugin from '../bb-plugin-focus-anchor/server.ts';
const events=new Map(), writes=[];
const config={hostName:'EVA-02',statePath:'/tmp/bridge.json'};
plugin({
 settings:{define:()=>({get:async()=>config,onChange:()=>{}})},
 events:{on:(name,handler)=>events.set(name,handler)},
 sdk:{threads:{list:async()=>[],listRunning:async()=>[]},hosts:{list:async()=>[{id:'eva',name:'EVA-02',status:'connected'}]},files:{write:async input=>writes.push(input)}},
 server:{loopbackBaseUrl:'http://127.0.0.1:1'},http:{route:()=>{}},log:{warn:message=>{throw new Error(message)}}
});
await new Promise(setImmediate);
events.get('thread.idle')({thread:{id:'thr_example',title:'Fix timer'},lastAssistantText:'Saved\n  the timer fix. '+ 'x'.repeat(300)});
await new Promise(setImmediate);
const published=JSON.parse(writes.at(-1).content);
assert.equal(writes.at(-1).path,config.statePath);
assert.equal(published.recentFinished[0].lastAction.length,240);
assert.match(published.recentFinished[0].lastAction,/^Saved the timer fix\./);
events.get('thread.active')({thread:{id:'thr_example',title:'Fix timer'}});
await new Promise(setImmediate);
assert.equal(JSON.parse(writes.at(-1).content).active[0].lastAction,undefined);
console.log('Bridge settings, summary bounds, and restart transition passed');
