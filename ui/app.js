'use strict';
const $=s=>document.querySelector(s), $$=s=>[...document.querySelectorAll(s)];
const send=(cmd,data={})=>window.ipc.postMessage(JSON.stringify({cmd,...data}));
const esc=s=>String(s??'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const paths={
min:'M4 12h16',max:'M5 5h14v14H5z',restore:'M5 8h11v11H5zM8 8V5h11v11h-3',
download:'M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4',
back:'m14 5-7 7 7 7',moon:'M20 15A9 9 0 0 1 9 3a9 9 0 1 0 11 12Z',
sun:'M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1',
panel:'M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2M9 4v16M6 8h.1M6 11h.1',
plus:'M5 12h14M12 5v14',search:'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0m-2 5 6 6',
box:'m12 2 9 5v10l-9 5-9-5V7zM3 7l9 5 9-5m-9 5v10M7.5 4.5l9 5',
book:'M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14',
down:'m6 9 6 6 6-6',up:'M12 20V4m-7 7 7-7 7 7',x:'M6 6l12 12M6 18 18 6',
cpu:'M5 5h14v14H5zM9 9h6v6H9zM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3',
gear:'M10 2h4l.7 2.5 2.2 1.3 2.5-.6 2 3.5-1.8 2v2.6l1.8 2-2 3.5-2.5-.6-2.2 1.3L14 22h-4l-.7-2.5-2.2-1.3-2.5.6-2-3.5 1.8-2v-2.6l-1.8-2 2-3.5 2.5.6 2.2-1.3zM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0',
sliders:'M3 7h10m4 0h4M3 17h4m4 0h10M17 7a2 2 0 1 1-4 0 2 2 0 0 1 4 0M11 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0',
clip:'M20 11 11 20a6 6 0 0 1-8.5-8.5L12 2a4 4 0 0 1 5.7 5.7l-9.5 9.5a2 2 0 0 1-2.8-2.8l9-9',
arrow:'M5 19 19 5M6 5h13v13',file:'M6 3h8l5 5v13H5V3zm8 0v6h5M9 13h6m-6 4h4',
code:'M7 7l-5 5 5 5m10-10 5 5-5 5M14 4l-4 16',
pen:'M14 5 4 15l-1 6 6-1L21 8l-5-5zM13 6l5 5',
bulb:'M9 18c0-3-4-4-4-9a7 7 0 1 1 14 0c0 5-4 6-4 9zM10 21h4',
chat:'M20 14a3 3 0 0 1-3 3H9l-6 4V7q0-3 3-3h11q3 0 3 3z',
dots:'M5 12h.2m6.7 0h.2m6.7 0h.2',copy:'M9 9h12v12H9zM15 6V3H3v12h3',
check:'M4 12l5 5L20 6',retry:'M3 10a9 9 0 1 1 1 7M3 4v6h6',
clock:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 6v6l4 2',
mic:'M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3M5 11a7 7 0 0 0 14 0M12 18v3',
export:'M12 15V3m-4 4 4-4 4 4M5 13v6h14v-6',lock:'M6 11h12v10H6zM8 11V7a4 4 0 0 1 8 0v4',
globe:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18',
zap:'M13 2 4 14h7l-1 8 9-12h-7z',wrap:'M3 6h18M3 12h15a3 3 0 0 1 0 6h-4m2-2-2 2 2 2M3 18h7',
info:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 11v6M12 7.5v.1',alert:'M12 3 2 20h20zM12 10v4M12 17v.1',spark:'M12 3l2.2 6.8L21 12l-6.8 2.2L12 21l-2.2-6.8L3 12l6.8-2.2z',cap:'M2 9l10-5 10 5-10 5zM6 11v5q6 4 12 0v-5M22 9v6'
};
const icon=n=>'<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="'+(n==='dots'?3.6:1.65)+'" stroke-linecap="round" stroke-linejoin="round"><path d="'+paths[n]+'"/></svg>';
const logo='<svg aria-hidden="true"><use href="#mark"/></svg>';
$$('[data-icon]').forEach(el=>el.insertAdjacentHTML('afterbegin',icon(el.dataset.icon)));
$$('.logo').forEach(el=>el.innerHTML=logo);
const prompts=[
 ['file','Summarize text','Turn long notes into a short list of key points.','Summarize the following text in three clear bullet points.\n\n'],
 ['code','Write code','Build a function or work through a bug.','Help me write a function that '],
 ['pen','Draft a message','Find the right words for an email or reply.','Draft a short, friendly message about '],
 ['bulb','Explain a topic','Break down an idea with a simple example.','Explain this topic in simple terms and give an example. The topic is '],
 ['book','Study a subject','Practice with questions, one at a time.','Quiz me on the following subject. Ask one question at a time and wait for my answer.\n\n'],
 ['check','Make a plan','Split a project into manageable steps.','Create a step-by-step plan for ']
];
function paintModes(){$('#modes').innerHTML=Object.entries(modes).map(([k,m],i)=>'<button class="'+(k===settings.mode?'chosen':'')+'" data-action="setMode" data-n="'+i+'">'+icon(m.icon)+m.name+'</button>').join('')}
$('#cards').innerHTML=prompts.slice(0,4).map(([i,t,d],n)=>'<button data-action="prompt" data-n="'+n+'"><b>'+icon(i)+esc(t)+icon('arrow')+'</b><span>'+esc(d)+'</span></button>').join('');
const input=$('#prompt'), dialog=$('dialog'), thread=$('#thread'), screenEl=$('#screen');
const defaults={context:16384,limit:2048,theme:'light',controls:'windows',glow:true,kv:'q8_0',gpu:true,spec:true,think:false,preload:true,top_p:0.95,min_p:0.05,repeat_penalty:1.05,idle:10,lanes:6,font:15,temperature:0.6,
 system:'You are a helpful assistant. Give clear, concise answers.',threads:2,selected:'',mode:'general',online:false,
 voiceLang:'en',voiceModel:'',voiceSend:false,voiceCommands:true,silence:1300};
const modes={
 general:{name:'General',icon:'chat',hint:'Everyday questions and tasks'},
 code:{name:'Code',icon:'code',temperature:.2,hint:'Write, review and debug code',system:'You are an expert software engineer. Write correct, complete, idiomatic code. Put code in fenced blocks with a language tag. Explain briefly what the code does and point out edge cases. If a request is ambiguous, state your assumption.'},
 study:{name:'Study',icon:'cap',temperature:.5,hint:'Learn step by step with a tutor',system:'You are a patient, encouraging tutor. Explain concepts step by step with simple language and concrete examples. Use short headings and lists. End with one quick question that checks understanding. If the student answers, give clear feedback.'},
 write:{name:'Write',icon:'pen',temperature:.8,hint:'Draft, edit and polish text',system:'You are a skilled writing assistant. Match the requested tone, keep sentences clear and natural, and avoid filler. When editing, keep the author voice and explain major changes briefly.'}
};
let settings={...defaults},chats=[],models=[],devices=[],version='',cores=2,current=null,attachment=null,temporary=false,busy=false,loaded=false,seq=0;
let popup='',toastTimer,releaseTimer,ramInfo='',working=null,editing=null,autoScroll=true,pendingNav;
const pick=()=>models.find(m=>!m.adapter&&m.path===settings.selected);
const fallbackPath=()=>models.find(m=>!m.adapter)?.path||'';
const effectiveContext=()=>Math.min(settings.context,pick()?.context||131072);
const currentName=()=>pretty(pick());
const fmtSize=bytes=>bytes>=1e9?(bytes/1e9).toFixed(2)+' GB':Math.round(bytes/1e6)+' MB';
function pretty(m){
 if(!m)return 'Select model';
 const name=m.name.replace(/[-_.](?:instruct[-_.])?(?:i?q\d|bf16|f16|f32)[\w.-]*$/i,'').replace(/[-_]/g,' ');
 return name.replace(/^qwen/i,'Qwen ').replace(/\b(\d+(?:\.\d+)?)b\b/ig,'$1B').replace(/\s+/g,' ').trim()||m.name;
}
function save(){send('save',{state:{settings,chats,queue}})}
function toast(message){
 clearTimeout(toastTimer);$('#toast').textContent=message;$('#toast').hidden=false;
 toastTimer=setTimeout(()=>$('#toast').hidden=true,4200);
}
function release(){clearTimeout(releaseTimer);send('unload');loaded=false;preloading=false}
function choose(path){
 if(path!==settings.selected)release();
 settings.selected=path;save();chromeUI();preload();
}
function renderHistory(){
 $('#history').innerHTML=chats.map((c,n)=>'<div class="hist '+(c===current?'selected':'')+'"><button data-action="load" data-n="'+n+'">'+icon('chat')+'<span>'+esc(c.title)+'</span></button><button class="icon" title="Rename or delete" data-action="edit" data-n="'+n+'">'+icon('dots')+'</button></div>').join('')||'<div class="empty">No chats yet</div>';
}
function chromeUI(){
 $$('.model').forEach(el=>el.textContent=currentName());
 $('#ctx').textContent=Math.round(effectiveContext()/1024)+'K';
 const mode=modes[chatMode()]||modes.general;
 $('#style').innerHTML=icon(mode.icon)+mode.name;
 $('#style').title='Assistant mode · '+mode.hint;
 $('#status').innerHTML=settings.online?'<i class="dot net"></i>Downloads on':'<i class="dot'+(loaded?' warm':'')+'"></i>'+(loaded?'Ready · offline':'Offline');
 $('#status').title=settings.online?'Model downloads may use the internet. Chats stay on this PC.':'Mote is not using the internet.';
 $('#export').hidden=!current||temporary;
 usageUI();
 $('#title').textContent=temporary?'Temporary chat':current?.title||'New chat';
 $('#private').setAttribute('aria-pressed',temporary);
 $('#hint').textContent=!pick()?'Open a GGUF model to start chatting offline.':temporary?'This conversation won’t be added to your history.':'Chat with a local model. Everything stays on this PC.';
 $('#send').innerHTML=busy?'<svg viewBox="0 0 20 20"><rect x="4" y="4" width="12" height="12" rx="2" fill="white"/></svg>':icon('up');
 $('#send').title=busy?'Stop (Esc)':'Send (Enter)';
 $('#send').setAttribute('aria-label',busy?'Stop generating':'Send message');
 $('#caption').textContent=temporary?'Temporary chat · Messages won’t be saved.':'Mote runs offline. Check important answers.';
 $('#home').hidden=!!current;thread.hidden=!current;
 $('#file').hidden=!attachment;
 $('#file').innerHTML=attachment?icon('file')+'<span class="truncate">'+esc(attachment.name)+'</span><button class="icon" data-action="detach" title="Remove file">'+icon('x')+'</button>':'';
 renderHistory();applyStyle();
}
const chatMode=()=>current?.mode||settings.mode;
function assistantBody(m,live){
 if(live)return '<div class="think-slot">'+thinking(m,true)+'</div><div class="text md"><div class="md-stable"></div><div class="md-tail"></div></div>';
 return thinking(m,false)+'<div class="text md">'+markdown(m.content)+'</div>';
}
function renderThread(){
 const msgs=current?.messages||[];
 const lastUser=msgs.findLastIndex(m=>m.role==='user');
 thread.innerHTML=msgs.map((m,n)=>{
  if(m.role==='user')return '<div class="message user">'+(m.file?'<div class="meta">'+icon('file')+esc(m.file.name)+'</div>':'')+'<div class="text">'+esc(m.content)+'</div>'+
   (n===lastUser&&!busy?'<button class="edit-msg" title="Edit and resend" data-action="editLast">'+icon('pen')+'</button>':'')+'</div>';
  const last=n===msgs.length-1;
  const active=last&&busy;
  return '<div class="message assistant"><div class="meta">'+logo+'<b>'+esc(m.name)+'</b></div><div class="body">'+assistantBody(m,active)+'</div>'+
   (active?'<span class="pending"><i class="orb"></i>'+(loaded?'Thinking…':'Loading model…')+'</span>':'<div class="actions">'+(m.content?'<button title="Copy reply" data-action="copy" data-n="'+n+'">'+icon('copy')+'</button>':'')+
   (last?'<button title="Try again" data-action="retry">'+icon('retry')+'</button>':'')+
   (m.speed?m.speed.toFixed(1)+' tok/s '+(m.used?' · '+m.used.toLocaleString()+' tokens ':''):'')+esc(m.error||m.note||'')+'</div>')+'</div>';
 }).join('');
}
// Streaming: tokens arrive in bursts (especially with speculative decoding), so reveal
// them at an eased, frame-locked pace and re-render only the unfinished last block.
const live={frame:0,shown:0,stable:'',thought:-1};
const caret=document.createElement('i');caret.className='caret';
function paintWorking(){if(!live.frame)live.frame=requestAnimationFrame(liveTick)}
function liveTick(){
 live.frame=0;if(!working)return;
 const full=working.content,backlog=full.length-live.shown;
 if(backlog>0){
  let next=live.shown+Math.max(2,Math.ceil(backlog/5));
  if(next<full.length&&/[\uD800-\uDBFF]/.test(full[next-1]))next++;
  live.shown=Math.min(full.length,next);
 }
 const body=thread.lastElementChild?.querySelector('.body');
 if(body){
  if(working.thought.length!==live.thought){
   const slot=body.querySelector('.think-slot'),open=slot.querySelector('details')?.open;
   slot.innerHTML=thinking(working,true);live.thought=working.thought.length;
   const d=slot.querySelector('details');if(d&&open!==undefined)d.open=open;
  }
  // Fold the thoughts away once the answer starts.
  if(working.content&&!live.folded){const d=body.querySelector('.think-slot details');if(d){d.open=false;d.querySelector('summary').innerHTML=icon('bulb')+'Thought for '+(working.thinkTime||1)+'s'}live.folded=true}
  const text=full.slice(0,live.shown),split=stableSplit(text),stable=text.slice(0,split);
  if(stable!==live.stable){body.querySelector('.md-stable').innerHTML=markdown(stable);live.stable=stable}
  const tail=body.querySelector('.md-tail');
  tail.innerHTML=parse(text.slice(split).split('\n'));
  let el=tail;
  while(el.lastElementChild&&!el.lastElementChild.matches('.code,.math,.table,.katex,hr,.task,br'))el=el.lastElementChild;
  if(text)el.append(caret);
 }
 const pending=$('.pending');if(pending)pending.hidden=!!(working.content||working.thought);
 if(autoScroll)bottom();
 if(live.shown<full.length)paintWorking();
}
let preloading=false;
function preload(){
 if(loaded||busy||preloading||!settings.preload||!pick())return;
 preloading=true;
 const {threads,kv,gpu,spec,think}=settings;
 send('preload',{config:{threads,context:effectiveContext(),kv,gpu,spec,think,model:settings.selected}});
}
function exportText(chat){
 return '# '+chat.title+'\n\n'+chat.messages.filter(m=>m.content||m.file).map(m=>
  (m.role==='user'?'## You\n\n':'## '+(m.name||'Assistant')+'\n\n')+(m.file?'*Attached: '+m.file.name+'*\n\n':'')+m.content).join('\n\n')+'\n';
}
function bottom(){screenEl.scrollTop=screenEl.scrollHeight}
screenEl.addEventListener('scroll',()=>{autoScroll=screenEl.scrollHeight-screenEl.scrollTop-screenEl.clientHeight<60});
function resize(){$('#composer').classList.toggle('filled',!!input.value.trim());input.style.height='';if(input.value)input.style.height=input.scrollHeight+'px'}
function navigate(chat=null,priv=false){
 if(busy)return toast('Stop the reply first.');
 if(temporary&&current&&chat!==current&&popup!=='discard'){
   pendingNav=()=>navigate(chat,priv);
   return modal('Discard temporary chat?','<p>This conversation will be lost when you leave.</p>'+buttons('discard','Discard chat'),'discard');
 }
 backChat();dismiss();current=chat;temporary=priv;attachment=null;input.value='';resize();chromeUI();renderThread();bottom();input.focus();
}

function generate(){
 if(!temporary)chats=[current,...chats.filter(c=>c!==current)];
 const messages=current.messages.filter(m=>m.content||m.file).map(m=>({role:m.role,content:m.content+(m.file?'\n\nAttached file: '+m.file.name+'\n\x60\x60\x60\n'+m.file.content+'\n\x60\x60\x60':'')}));
 const mode=modes[chatMode()]||modes.general;
 const system=(mode.system||settings.system).trim()+'\n\nFormat replies in Markdown: headings, lists, tables and fenced code blocks with a language tag where they help. Write math in LaTeX, inline as $...$ and display as $$...$$.';
 if(system.trim())messages.unshift({role:'system',content:system});
 clearTimeout(releaseTimer);busy=true;autoScroll=true;
 working={role:'assistant',name:currentName(),content:'',thought:'',started:Date.now()};
 if(!temporary)save();
 current.messages.push(working);
 Object.assign(live,{shown:0,stable:'',thought:-1,folded:false});
 chromeUI();renderThread();bottom();
 const {threads,kv,gpu,spec,think,limit,top_p,min_p,repeat_penalty}=settings;const context=effectiveContext();
 const temperature=mode.temperature??settings.temperature;
 send('chat',{id:++seq,request:{config:{threads,context,kv,gpu,spec,think,model:settings.selected},messages,temperature,limit,top_p,min_p,repeat_penalty}});
}
function submit(){
 if(busy){release();return finish('Stopped')}
 if(!pick())return library();
 const content=input.value.trim();
 if(!content&&!attachment){input.focus();return}
 if(!current)current={title:(content||attachment.name).replace(/\s+/g,' ').slice(0,56),messages:[],mode:settings.mode};
 current.messages.push({role:'user',content,file:attachment});
 attachment=null;input.value='';resize();generate();
}
function finish(error){
 if(!busy)return;
 busy=false;if(error)working.error=error;
 if(working.thought&&!working.thinkTime)working.thinkTime=Math.round((Date.now()-working.started)/1000);
 if(!working.thought)delete working.thought;
 delete working.started;
 working=null;chromeUI();renderThread();if(autoScroll)bottom();
 scheduleRelease();
 if(!temporary)save();
}
function memory(e){
 const gb=n=>(n/1073741824).toFixed(1);
 if(!e.total)return;
 ramInfo=gb(e.available)+' GB free of '+gb(e.total)+' GB';
 $('#ram').textContent=gb(e.available)+' GB RAM available';
 $('#meter').innerHTML=Array.from({length:30},(_,i)=>'<i class="'+(i<Math.round((1-e.available/e.total)*30)?'used':'')+'"></i>').join('');
}
window.receive=e=>{
 if(pageEvent(e)||voiceEvent(e))return;
 if(e.id!=null&&(e.id!==seq||!busy))return;
 switch(e.type){
 case 'init':
  cores=Math.min(e.cores,128);models=e.models;defaults.threads=Math.max(1,Math.min(8,Math.ceil(cores/2)));
  settings={...defaults,...e.state?.settings};settings.threads=Math.min(cores,settings.threads);
  if('compact' in settings){settings.kv=settings.compact?'q8_0':'f16';delete settings.compact}
  if(!modes[settings.mode])settings.mode='general';
  whisper=e.whisper||[];version=e.version||'';
  if(settings.voiceModel&&!whisper.some(w=>w.path===settings.voiceModel))settings.voiceModel='';
  send('network',{allow:settings.online});
  chats=e.state?.chats||[];
  queue=e.state?.queue||[];
  if(!pick()){
   const adapter=models.some(m=>m.path===settings.selected&&m.adapter);
   settings.selected=fallbackPath();
   if(adapter)toast('The previous file is a LoRA adapter. '+(pick()?currentName()+' selected.':'Open a complete model to chat.'));
  }
  chromeUI();paintModes();input.focus();preload();break;
 case 'notice':toast(e.text);break;
 case 'memory':memory(e);break;
 case 'attach':attachment=e;dismiss();chromeUI();input.focus();break;
 case 'models':
  models=e.models;
  if(!busy)choose(e.selected||pick()?.path||fallbackPath());
  if(e.selected&&!busy){dismiss();backChat();toast(currentName()+' selected')}else if(page==='models')paintLibrary();
  break;
 case 'preloaded':if(preloading){preloading=false;loaded=true;scheduleRelease();chromeUI()}break;
 case 'preloadError':preloading=false;break;
 case 'ready':loaded=true;working.started=Date.now();if($('.pending'))$('.pending').innerHTML='<i class="orb"></i>Thinking…';break;
 case 'thought':working.thought+=e.text;paintWorking();break;
 case 'token':
  if(working.thought&&!working.content)working.thinkTime=Math.max(1,Math.round((Date.now()-working.started)/1000));
  working.content+=e.text;paintWorking();break;
 case 'limit':working.note='Reply limit reached';break;
 case 'trimmed':working.note='Earlier messages left out to fit context';break;
 case 'speed':working.speed=e.speed;break;
 case 'done':finish();break;
 case 'error':loaded=false;finish(e.error);break;
 }
};
function dismiss(){dialog.close();popup=''}
function modal(title,body,key=''){
 popup=key;$('h2').textContent=title;$('#body').innerHTML=body;
 if(!dialog.open)dialog.showModal();
}
const buttons=(action,text,extra='')=>'<div class="dialog-buttons">'+extra+'<button data-action="dismiss">Cancel</button><button class="primary" data-action="'+action+'">'+text+'</button></div>';
function library(){openLibrary()}
function performancePanel(){
 modal('This PC','<p>'+esc(ramInfo)+' · '+cores+' logical processors</p><div class="list"><div class="wide row">'+icon('cpu')+'<span>CPU inference<small>'+settings.threads+' threads · '+effectiveContext().toLocaleString()+' token context</small></span></div><div class="wide row">'+icon('box')+'<span>'+esc(currentName())+'<small>'+(pick()?fmtSize(pick().size)+' on disk · ':'')+(loaded?'Loaded':busy?'Loading':'Unloaded')+'</small></span></div></div><p>'+(settings.idle?'Release after '+settings.idle+' idle minutes.':'Automatic release is off.')+' Chats run through llama.cpp on this PC.</p><div class="dialog-buttons">'+(loaded&&!busy?'<button data-action="unload">Unload model</button>':'')+'<button class="primary" data-action="settings">Settings</button></div>');
}
function settingsPanel(){openSettings()}
function search(){
 modal('Search chats','<input id="query" placeholder="Search titles and messages…" autocomplete="off"><div class="list" id="results"></div>');
 const q=$('#query');
 q.oninput=()=>$('#results').innerHTML=chats.map((c,n)=>[c.title,...c.messages.map(m=>m.content)].join('\n').toLowerCase().includes(q.value.toLowerCase())?'<button data-action="load" data-n="'+n+'">'+icon('chat')+'<span>'+esc(c.title)+'</span></button>':'').join('')||'<p class="empty">No matching chats</p>';
 q.oninput();q.focus();
}

const actions={
 close:()=>send('close'),minimize:()=>send('minimize'),maximize:()=>send('maximize'),
 collapse:()=>document.body.classList.toggle('collapsed'),recents:()=>$('.recent').classList.toggle('folded'),
 new:()=>navigate(),private:()=>navigate(null,!temporary),load:n=>navigate(chats[n]),discard:()=>pendingNav(),
 search,models:library,settings:()=>settingsPanel(),performance:performancePanel,dismiss,
 unload:()=>{release();dismiss();toast('Model unloaded')},
 open:()=>send('open'),refresh:()=>send('refresh'),select:n=>{dismiss();choose(models[n].path);backChat();input.focus()},
 attach:()=>send('attach'),detach:()=>{attachment=null;chromeUI()},send:submit,
 prompts:()=>modal('Prompt library',prompts.map(([i,t,d],n)=>'<button class="wide" data-action="prompt" data-n="'+n+'">'+icon(i)+'<span>'+esc(t)+'<small>'+esc(d)+'</small></span></button>').join('')),
 prompt:n=>{dismiss();input.value=prompts[n][3]+input.value;resize();input.focus()},
 edit:n=>{editing=chats[n];modal('Edit chat','<input id="rename" maxlength="80" value="'+esc(editing.title)+'">'+buttons('rename','Save','<button style="margin-right:auto" class="danger" data-action="delete">Delete</button>'));$('#rename').select()},
 rename:()=>{editing.title=$('#rename').value.trim()||editing.title;save();chromeUI();dismiss()},
 delete:()=>modal('Delete chat?','<p>This permanently removes “'+esc(editing.title)+'” from this PC.</p>'+buttons('remove','Delete')),
 remove:()=>{chats=chats.filter(c=>c!==editing);if(current===editing)navigate();save();chromeUI();dismiss()},
 retry:()=>{if(!pick())return library();current.messages.pop();generate()},
 modePicker:()=>modal('Assistant mode','<p>Modes set the instructions and creativity for this chat.</p><div class="list">'+Object.entries(modes).map(([k,m],i)=>'<button class="wide '+(k===chatMode()?'selected':'')+'" data-action="setMode" data-n="'+i+'">'+icon(m.icon)+'<span>'+m.name+'<small>'+m.hint+(k==='general'?' · uses your system prompt':'')+'</small></span>'+(k===chatMode()?icon('check'):'')+'</button>').join('')+'</div>'),
 setMode:n=>{const k=Object.keys(modes)[n];settings.mode=k;if(current)current.mode=k;save();dismiss();chromeUI();paintModes();input.focus()},
 editLast:()=>{
  const i=current.messages.findLastIndex(m=>m.role==='user');if(i<0)return;
  const m=current.messages[i];current.messages.splice(i);
  input.value=m.content;attachment=m.file||null;resize();chromeUI();renderThread();input.focus();
  if(!current.messages.length&&!temporary){chats=chats.filter(c=>c!==current);current=null;chromeUI()}
  save();
 },
 export:()=>{if(current)send('export',{name:current.title,text:exportText(current)})},
 copy:n=>{
  const area=document.createElement('textarea');area.value=current.messages[n].content;area.style.position='fixed';area.style.left='-9999px';document.body.append(area);area.select();
  const ok=document.execCommand('copy');area.remove();toast(ok?'Reply copied':'Select the text and press Ctrl+C to copy.');
 }
};
function act(action,n){
 if(busy&&['apply','edit','remove','retry','select','open','unload'].includes(action)){dismiss();return toast('Stop the reply first.')}
 actions[action]?.(n);
}
document.addEventListener('click',e=>{
 const button=e.target.closest('[data-action]');
 if(button)act(button.dataset.action,Number(button.dataset.n));
 if(e.target===dialog){
  const r=dialog.getBoundingClientRect();
  if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)dismiss();
 }
});
document.addEventListener('mousedown',e=>{
 if(e.button===0&&e.target.closest('.drag')&&!e.target.closest('button')){
   if(e.detail===2)send('maximize');else send('drag');
 }
});
dialog.addEventListener('close',()=>{if(!dialog.open)popup=''});
document.addEventListener('keydown',e=>{
 if(dialog.open){if(e.key==='Enter'&&e.target.id==='rename')act('rename');return}
 if(e.key==='Escape'){if(voiceState!=='idle')send('voiceCancel');else if(page)backChat();else if(busy)submit()}
 if(e.ctrlKey){
  const cmd={n:'new',k:'search',b:'collapse',',':'settings',o:'open',m:'voice',e:'export'}[e.key.toLowerCase()];
  if(cmd){e.preventDefault();act(cmd)}
 }
 if(e.target===input&&e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();if(!busy)submit()}
});
input.addEventListener('input',()=>{resize();preload()});
