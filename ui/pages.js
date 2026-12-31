let page='',tab='Discover',group='Appearance',queue=[],activeDownload=false;
let results=[],versions=[],repo='',query='',hubSeq=0,notice='',waiting=false,progress={};
const panel=$('#page');
const isDark=()=>settings.theme==='dark'||(settings.theme==='system'&&matchMedia('(prefers-color-scheme: dark)').matches);
function applyStyle(){
 document.documentElement.classList.toggle('dark',isDark());
 document.body.classList.toggle('mac',settings.controls==='mac');
 document.body.classList.toggle('glow',settings.glow);
 document.documentElement.style.setProperty('--reading',settings.font+'px');
 $('[data-action=theme]').innerHTML=icon(isDark()?'sun':'moon');
 $('#dlBadge').textContent=queue.length?(activeDownload&&progress.bytes?Math.floor(100*progress.bytes/queue[0].size)+'%':queue.length):'';
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change',applyStyle);
function usageUI(){
 const used=current?.messages.at(-1)?.used||0,ctx=effectiveContext();
 $('#context').innerHTML=(used?used.toLocaleString()+' / ':'')+ctx.toLocaleString()+' context '+icon('clock');
 $('#context').title=used?'Tokens used by the last request':'Maximum tokens for this model';
}
function scheduleRelease(){
 clearTimeout(releaseTimer);
 if(loaded&&!busy&&settings.idle)releaseTimer=setTimeout(release,settings.idle*60000);
}
function backChat(){
 page='';panel.hidden=true;panel.innerHTML='';document.body.classList.remove('inPage');
 $$('aside .active').forEach(b=>b.classList.remove('active'));
 chromeUI();
}
function showPage(name,title,html){
 dismiss();
 if(page!==name)panel.scrollTop=0;
 page=name;panel.hidden=false;document.body.classList.add('inPage');
 $$('aside [data-action]').forEach(b=>b.classList.toggle('active',b.dataset.action===name));
 panel.innerHTML=`<div class="pagebody"><button class="return" data-action="back">${icon('back')} Back to chat</button><h1>${title}</h1>${html}</div>`;
}
const tabs=(labels,current,action)=>'<div class="tabs">'+labels.map((s,i)=>`<button data-action="${action}" data-n="${i}" class="${s===current?'selected':''}">${s}</button>`).join('')+'</div>';
const groups=['Appearance','Inference','Voice','Downloads','Privacy','Legal'];
const ddValues={};
const settingValue=key=>key==='offline'?!settings.online:key==='voiceModel'?settings.voiceModel||whisper[0]?.path:settings[key];
function setting(key,title,help,values){
 const value=settingValue(key);
 if(values==='toggle')return `<label class="pref"><span>${title}<small>${help}</small></span><input role="switch" type="checkbox" data-key="${key}" ${value?'checked':''}></label>`;
 ddValues[key]=values.map(v=>Array.isArray(v)?v:[v,v]);
 const label=(ddValues[key].find(([v])=>v===value)||ddValues[key][0]||['',''])[1];
 return `<div class="pref"><span>${title}<small>${help}</small></span><button class="select-btn" data-action="dd" data-key="${key}" aria-haspopup="listbox" aria-expanded="false"><span>${esc(label)}</span>${icon('down')}</button></div>`;
}
// Optional NVIDIA CUDA engine: shown only when an NVIDIA GPU is found.
let gpuInfo={nvidia:null,cuda:false,size:0},cudaJob=null;
function cudaCard(){
 const n=gpuInfo.nvidia;if(!n)return '';
 if(cudaJob)return '<div class="pref"><i class="spinner"></i><span>Installing the CUDA engine<small>'+esc(cudaJob.text||'Starting')+'</small></span></div>';
 if(gpuInfo.cuda)return setting('cuda','NVIDIA CUDA engine','Runs models with CUDA on your '+esc(n.name)+' ('+fmtSize(n.vram)+'). Usually faster than Vulkan on NVIDIA, especially for long prompts. Mote falls back to Vulkan if a model will not load.','toggle');
 if(!n.supported)return '<div class="pref warn"><i class="tile">'+icon('alert')+'</i><span>'+esc(n.name)+' found<small>The CUDA engine needs NVIDIA driver 528 or newer (you have '+esc(n.driver)+'). Update the driver to use it; Vulkan works meanwhile.</small></span></div>';
 return '<div class="pref"><i class="tile">'+icon('zap')+'</i><span>Faster engine for your '+esc(n.name)+'<small>Download llama.cpp built for NVIDIA CUDA ('+fmtSize(gpuInfo.size)+', once). It is usually faster than the built-in Vulkan engine on NVIDIA GPUs, especially for long prompts.</small></span><button class="primary" data-action="cudaInstall">'+icon('download')+' Get CUDA engine</button></div>';
}
function applySetting(key,value){
 const restart=['context','threads','kv','gpu','spec','think','cuda'];
 if(busy&&restart.includes(key)){openSettings();return toast('Wait for the reply to finish.')}
 if(restart.includes(key))release();
 if(key==='offline'){setOnline(!value);openSettings();return}
 settings[key]=value;
 save();chromeUI();scheduleRelease();
 if(restart.includes(key)||key==='preload')preload();
 const btn=panel.querySelector('.select-btn[data-key="'+key+'"] span');
 if(btn)btn.textContent=(ddValues[key].find(([v])=>v===value)||[,value])[1];
}
function openSettings(){
 let content='';
 if(group==='Appearance'){
  content='<div class="themes">'+['light','dark','system'].map((theme,i)=>`<button class="${theme===settings.theme?'chosen':''}" data-action="chooseTheme" data-n="${i}"><div class="mini ${theme}"><span></span><i></i><b></b></div>${['Light','Dark','System'][i]}${theme===settings.theme?icon('check'):''}</button>`).join('')+'</div>'+
  setting('controls','Window controls','Choose where the window buttons appear.',[['windows','Windows · right'],['mac','macOS · left']])+
  setting('glow','Composer glow','A soft edge light fades as you type.','toggle')+
  setting('font','Chat text size','Applies to your messages and model replies.',[13,14,15,16,17,18,20].map(n=>[n,n+' px']));
 }else if(group==='Inference'){
  const cap=pick()?.context;
  const gpu=devices[0];
  content=cudaCard()+setting('gpu','GPU acceleration',gpu?esc(gpu.name)+' · '+fmtSize(gpu.total)+'. Layers that do not fit stay in RAM automatically.':'No Vulkan GPU detected. Mote will use the CPU.','toggle')+
  setting('context','Context window',cap?'This model is capped at '+cap.toLocaleString()+' tokens. Larger windows need more memory; compress the KV cache to fit more.':'Limited by your model and available memory.',[2,4,8,16,32,64,128,256].map(n=>[n*1024,n+'K tokens']))+
  setting('kv','KV cache','Compressing the cache fits 2-4x longer chats in the same memory.',[['auto','Automatic · recommended'],['f16','Full precision · fastest'],['q8_0','8-bit · half the memory'],['q4_0','4-bit · longest context']])+
  setting('preload','Keep model ready','Load the model when Mote opens or when you start typing, so replies start instantly.','toggle')+
  setting('spec','Speculative decoding','Drafts repeated text such as code edits, so replies stream faster. Output is unchanged.','toggle')+
  setting('think','Thinking','Let reasoning models think before answering. Slower, often smarter.','toggle')+
  setting('limit','Reply limit','Room is reserved for your prompt.',[256,512,1024,2048,4096,8192,16384,32768])+
  setting('threads','CPU threads',cores+' logical processors available.',Array.from({length:cores},(_,i)=>i+1))+
  setting('idle','Unload when idle','Free memory between sessions.',[[1,'1 minute'],[5,'5 minutes'],[15,'15 minutes'],[30,'30 minutes'],[0,'Never']])+
  [['temperature','Temperature','General mode only. Code, Study and Write modes set their own.',0,1.5,.05],['top_p','Top P','Limit sampling to the most likely tokens.',.05,1,.05],['min_p','Min P','Drop unlikely tokens. Keeps small models on track.',0,.3,.01],['repeat_penalty','Repeat penalty','Discourage loops and repeated phrases.',1,1.5,.01]].map(([k,t,d,a,b,s])=>`<label class="pref"><span>${t}<small>${d}</small></span><output>${settings[k]}</output><input type="range" min="${a}" max="${b}" step="${s}" value="${settings[k]}" data-key="${k}"></label>`).join('')+
  `<label class="pref vertical">System prompt<textarea id="system" data-key="system" placeholder="How should the model respond?">${esc(settings.system)}</textarea></label>`;
 }else if(group==='Legal'){
  content='<div class="pref warn"><i class="tile">'+icon('shield')+'</i><span>You are in control, and responsible<small>Mote runs models locally and the developers never see your data. Whatever you generate, and every model you choose to download and run, is your responsibility. AI output can be wrong; check it before relying on it.</small></span></div>'+
  '<div class="pref"><span>Privacy policy<small>What stays on your PC, and the only times Mote uses the internet.</small></span><button class="soft" data-action="legal" data-key="privacy">Read</button></div>'+
  '<div class="pref"><span>Terms of use<small>Acceptable use, no warranty, and limits of liability.</small></span><button class="soft" data-action="legal" data-key="terms">Read</button></div>'+
  '<div class="pref"><span>Third-party notices<small>Open-source components and model licenses.</small></span><button class="soft" data-action="legal" data-key="notices">Read</button></div>'+
  '<div class="pref"><span>Your agreement<small>'+(settings.termsAt?'Accepted on '+new Date(settings.termsAt).toLocaleDateString():'Not accepted yet')+' · Mote '+esc(version)+' · MIT License</small></span><button class="soft" data-action="showTerms">Review</button></div>';
 }else if(group==='Voice'){
  content=(whisper.length?setting('voiceModel','Whisper model','Speech is transcribed on this PC. Add ggml-*.bin models to models\\whisper for higher accuracy.',whisper.map(w=>[w.path,w.name+' · '+fmtSize(w.size)])):'<div class="pref"><span>No Whisper model<small>Put a ggml-*.bin model in models\\whisper beside Mote.exe.</small></span></div>')+
  setting('voiceLang','Spoken language','Pick your language for the best accuracy.',voiceLanguages)+
  setting('silence','Stop after silence','Listening ends when you pause this long.',[[800,'0.8 seconds'],[1300,'1.3 seconds'],[2000,'2 seconds'],[3500,'3.5 seconds']])+
  setting('voiceSend','Send after speaking','Send the message as soon as it is transcribed.','toggle')+
  setting('voiceCommands','Voice commands','Say “new chat”, “send”, “stop”, “clear”, “try again”, “copy that”, “dark mode” or “open settings”.','toggle')+
  '<div class="pref"><span>Shortcut<small>Press Ctrl+M or tap the mic to talk. Esc cancels.</small></span>'+icon('mic')+'</div>';
 }else if(group==='Downloads'){
  content=setting('lanes','Parallel connections','Applies to the next download. More connections can help on fast networks.',[1,2,4,6,8])+
   '<div class="pref"><span>Model storage<small>Downloads go into the models folder beside Mote.exe. Partial downloads can resume after restarting.</small></span><button class="soft" data-action="downloads">Downloads</button></div>';
 }else{
  content=setting('offline','Offline mode','Mote never connects to the internet. Chats, voice and models all run on this PC. Turn off only to browse and download models from Hugging Face.','toggle')+
  '<div class="pref"><span>Local inference<small>Messages, voice and attachments are processed by llama.cpp and whisper.cpp on this computer. The model server only listens on 127.0.0.1 with a private key.</small></span>'+icon('lock')+'</div><div class="pref"><span>Chat history<small>Regular chats and attachments are stored in plain text in %LOCALAPPDATA%\\Mote. Start a temporary chat to skip history.</small></span><button class="soft" data-action="temporary">Start temporary</button></div>';
 }
 showPage('settings','Settings',tabs(groups,group,'group')+'<div class="sheet">'+content+'</div><div class="subline"><span>Changes save automatically</span><button class="soft" data-action="resetSettings">Restore defaults</button></div>');
}
panel.addEventListener('input',e=>{
 if(e.target.type==='range')e.target.previousElementSibling.textContent=e.target.value;
});
panel.addEventListener('change',e=>{
 const el=e.target,key=el.dataset.key;
 if(!key)return;
 applySetting(key,el.type==='checkbox'?el.checked:el.type==='range'?+el.value:el.value);
});
const libraryTabs=['Chat','Vision','Image','Voice','On this PC'];
const tierDot=f=>'<i class="fit '+f.tier+'"></i>'+esc(f.label);
function curated(kind){
 const ids=Object.keys(packInfo[kind]);
 const intro={vision:'Vision models understand images you attach or paste. Each download includes its vision projector.',image:'Image models for Image studio. Generation runs on this PC.',voice:'Voices for Voice studio. Speech is generated on this PC.'}[kind];
 return '<p>'+intro+'</p><div class="packs">'+ids.map(id=>{
  const info=packInfo[kind][id],f=fit(kind,id),state=packState(kind,id);
  const btn=state==='installed'?(kind==='vision'?'<button class="soft" data-action="usePack" data-key="'+id+'">'+icon('check')+' Use</button>':'<button class="soft" disabled>'+icon('check')+' Installed</button>'):
   state==='queued'?'<button class="soft" data-action="downloads">Queued</button>':'<button class="primary" data-action="getPack" data-key="'+kind+'/'+id+'">'+icon('download')+' '+fmtSize(f.size)+'</button>';
  return '<div class="pack"><div class="pack-top"><b>'+esc(info.name)+'</b>'+(info.tag?'<em>'+esc(info.tag)+'</em>':'')+'</div><p>'+esc(info.desc)+'</p><div class="pack-foot"><span>'+tierDot(f)+(f.tps?' · ~'+Math.round(f.tps)+' tok/s':'')+'</span>'+btn+'</div></div>';
 }).join('')+'</div>';
}
const presets=['Qwen3-4B','Qwen3-8B','Qwen3-30B-A3B','Qwen2.5-Coder','gpt-oss-20b','Gemma-3','DeepSeek-R1-Distill','Phi-4-mini','Llama-3.2-3B'];
function setOnline(on){
 settings.online=on;send('network',{allow:on});save();chromeUI();
 if(!on&&activeDownload){progress.phase='Paused';activeDownload=false}
 toast(on?'Model downloads on. Chats still stay on this PC.':'Offline mode on. Mote will not use the internet.');
}
function fitLabel(size){
 const gpu=settings.gpu&&devices[0];
 if(gpu&&size*1.15<gpu.free)return 'Fits on GPU';
 if(size*1.15<available)return gpu?'GPU + RAM':'Fits in RAM';
 return 'Larger than free memory · streams from disk, slow';
}
const compactNum=n=>new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:1}).format(n||0);
function fetchHub(){
 waiting=true;notice='';
 send(repo?'files':'catalog',{query:repo||query,seq:++hubSeq});
 paintLibrary();
}
function openLibrary(){
 if(!libraryTabs.includes(tab))tab='Chat';
 if(['Image','Voice'].includes(tab))send('packs');
 if(!settings.online&&tab==='Chat'){paintLibrary();return}
 if(!results.length&&!repo&&!waiting&&tab==='Chat'){fetchHub();return}
 paintLibrary();
}
function paintLibrary(){
 let content='';
 if(tab==='On this PC'){
  content='<div class="subline"><span>Drop a GGUF here or open it from disk.</span><button class="soft" data-action="refresh">'+icon('retry')+' Refresh</button></div><div class="sheet">'+
  models.map((m,i)=>`<div class="pref"><i class="tile">${icon(m.vision||m.projector?'eye':'box')}</i><span title="${esc(m.path)}">${esc(pretty(m))}<small>${esc(m.name)} · ${fmtSize(m.size)}${m.context&&!m.projector?' · '+m.context.toLocaleString()+' context':''}${m.vision?' · Sees images':''}</small>${m.adapter?'<small>Requires a matching base model. Cannot run on its own.</small>':m.projector?'<small>Gives the chat model in this folder the ability to see images.</small>':''}</span>${m.adapter?'<small>LoRA adapter</small>':m.projector?'<small>Vision projector</small>':'<button class="soft" data-action="select" data-n="'+i+'">'+(m===pick()?icon('check')+' Selected':'Use model')+'</button>'}</div>`).join('')+
  (!models.length?'<div class="pref">No local models yet</div>':'')+'</div>';
 }else if(tab==='Vision'||tab==='Image'||tab==='Voice'){
  content=curated(tab.toLowerCase());
 }else if(!settings.online){
  content='<div class="sheet offline-card"><div class="pref"><i class="tile">'+icon('lock')+'</i><span>Offline mode is on<small>Mote is not connected to the internet. To get a new model, allow downloads from Hugging Face, or open a GGUF file you already have.</small></span><button class="primary" data-action="goOnline">'+icon('globe')+' Allow downloads</button></div></div>';
 }else {
  if(!repo){
   content=`<form id="hubSearch">${icon('search')}<input id="term" maxlength="160" placeholder="Search Hugging Face for GGUF models" value="${esc(query)}" autocomplete="off"><button class="primary">Search</button></form><div class="chips">${presets.map((p,i)=>`<button data-action="preset" data-n="${i}">${p}</button>`).join('')}</div>`;
  }else content=`<button class="return" data-action="results">${icon('back')} Search results</button><h2 class="repo">${esc(repo)}</h2><p>Choose a single-file quantization. Q4_K_M is a good starting point for CPU use.</p>`;
  if(waiting)content+='<div class="pref"><i class="spinner"></i> Fetching from Hugging Face…</div>';
  else if(notice)content+='<div class="pref"><span>'+esc(notice)+'</span><button class="soft" data-action="retryHub">Retry</button></div>';
  else if(repo){
   content+='<div class="sheet">'+versions.map((m,i)=>{
     const installed=models.some(x=>x.name===m.file.split('/').pop().slice(0,-5)&&x.size===m.size);
     const pending=queue.some(x=>x.hash===m.hash);
     const proj=/mmproj/i.test(m.file);
     return `<div class="pref"><span>${proj?icon('eye')+' ':''}${esc(m.file)}<small>${fmtSize(m.size)} · ${proj?'Vision projector. Download it next to the model so the model can see images':fitLabel(m.size)}</small></span><button class="soft" data-action="${pending?'downloads':'getModel'}" data-n="${i}" ${installed?'disabled':''}>${installed?'Installed':pending?'Queued':icon('download')+' Download'}</button></div>`;
   }).join('')+(!versions.length?'<div class="pref">No supported single-file GGUFs with a published SHA-256.</div>':'')+'</div>';
  }else {
   content+='<div class="subline"><span>'+(query?'Search results':'Popular GGUF models')+'</span><span>Hugging Face · by downloads</span></div><div class="catalog">'+results.map((m,i)=>{
    const [owner,name]=m.repo.split('/');
    return `<button data-action="repo" data-n="${i}"><div class="publisher"><i>${esc(owner[0].toUpperCase())}</i>${esc(owner)}</div><strong>${esc(name.replace(/-GGUF$/i,''))}</strong><small>${icon('download')} ${compactNum(m.downloads)} <span>GGUF</span>${icon('arrow')}</small></button>`
   }).join('')+'</div>'+(!results.length?'<p>No matches. Try a family name like Qwen.</p>':'');
  }
 }
 showPage('models','Model library','<div class="subline">'+tabs(libraryTabs,tab,'tab')+'<button class="soft" data-action="open">'+icon('plus')+' Open GGUF</button></div>'+content+'<p class="third-party">'+icon('shield')+' Models are made and published by third parties, not by Mote. You choose what to download and how you use it; check each model’s license. <button class="linkish" data-action="legal" data-key="terms">Terms of use</button></p>');
 if($('#hubSearch'))$('#hubSearch').onsubmit=e=>{e.preventDefault();query=$('#term').value.trim();fetchHub()};
}

let available=0;
function renderDownloads(){
 let list=queue.map((m,i)=>{
  const running=i===0&&activeDownload;
  const pct=Math.min(100,100*(i?0:progress.bytes||0)/m.size);
  const speed=running&&progress.speed?' · '+(progress.speed/1e6).toFixed(1)+' MB/s · '+Math.ceil((m.size-progress.bytes)/progress.speed)+'s left':'';
  return `<div class="pref"><span>${esc(m.file)}<small>${esc(m.label||m.repo)} · ${fmtSize(m.size)}</small>
   ${i?'':`<progress value="${pct}" max="100"></progress><small>${esc(progress.phase||'Paused')} · ${pct.toFixed(1)}%${speed}</small>`}
   </span>${i?'Queued':`<button class="soft" data-action="${running?'pause':'resume'}">${running?'Pause':'Resume'}</button>`}
   ${running?'':`<button class="icon" title="Remove from queue, keep partial data" data-action="unqueue" data-n="${i}">${icon('x')}</button>`}</div>`
 }).join('');
 showPage('downloads','Downloads','<p>'+settings.lanes+' parallel connections · SHA-256 verification</p><div class="sheet">'+(list||'<div class="pref"><span>No pending downloads<small>Browse GGUF models to add one to the queue.</small></span><button class="soft" data-action="discover">Discover models</button></div>')+'</div><div class="subline"><span>Completed models appear in your local library.</span><button class="soft" data-action="installed">On this PC</button></div>');
}
function startNext(){
 if(!queue.length||activeDownload)return;
 activeDownload=true;progress={phase:'Connecting'};
 send('download',{model:queue[0],lanes:settings.lanes});
 applyStyle();if(page==='downloads')renderDownloads();
}
function pageEvent(e){
 switch(e.type){
 case 'memory':available=e.available;return false;
 case 'devices':devices=e.devices||[];if(page==='settings')openSettings();return true;
 case 'gpuInfo':gpuInfo=e;if(e.cuda&&settings.cuda===undefined){settings.cuda=true;save()}if(page==='settings')openSettings();return true;
 case 'cudaProgress':cudaJob={text:e.text};{const el=panel.querySelector('.pref .spinner+span small');if(el&&page==='settings')el.textContent=e.text;else if(page==='settings')openSettings()}return true;
 case 'cudaDone':
  cudaJob=null;if(settings.autoOfflineCuda){settings.autoOfflineCuda=false;setOnline(false)}
  if(e.error)toast(e.error);else{gpuInfo.cuda=!!e.cuda;settings.cuda=true;save();release();toast('CUDA engine installed. Models now run with CUDA.')}
  if(page==='settings')openSettings();return true;
 case 'window':{
  const el=$('#win [data-action=maximize]');el.innerHTML=icon(e.max?'restore':'max');el.title=e.max?'Restore':'Maximize';return true;
 }
 case 'usage':if(working){working.used=e.used;usageUI()}return true;
 case 'hub':
  if(e.seq!==hubSeq)return true;
  waiting=false;notice=e.error||'';
  if(repo)versions=e.rows||[];else results=e.rows||[];
  if(page==='models'&&tab==='Chat')paintLibrary();
  return true;
 case 'progress':progress=e;applyStyle();if(page==='downloads')renderDownloads();return true;
 case 'downloadEnd':
  activeDownload=false;
  if(e.error){progress.phase=e.error;progress.speed=0;if(e.error!=='Paused')toast(e.error)}
  else{
   const done=queue.shift(),more=queue.some(q=>q.pack&&q.pack===done.pack);
   if(!more)toast((done.label||'Model')+' is ready');
   if(done.dest)send('packs');
   progress={};save();startNext();
   if(!queue.length&&settings.autoOffline){settings.autoOffline=false;setOnline(false)}
   if(page==='models')paintLibrary();
  }
  applyStyle();if(page==='downloads')renderDownloads();return true;
 default:return false;
 }
}
Object.assign(actions,{
 dd:(_,el)=>{
  const key=el.dataset.key,value=settingValue(key);
  openMenu(el,ddValues[key].map(([v,label])=>({value:v,label:String(label),selected:v===value})),it=>applySetting(key,it.value));
 },
 back:backChat,downloads:renderDownloads,discover:()=>{tab='Chat';repo='';openLibrary()},libraryTab:(_,el)=>{tab=el.dataset.key;repo='';openLibrary()},
 getPack:(_,el)=>{const [k,id]=el.dataset.key.split('/');getPack(k,id)},
 confirmPack:()=>{const [k,id]=popup.slice(5).split('/');dismiss();settings.autoOffline=true;setOnline(true);getPack(k,id)},
 usePack:(_,el)=>{dismiss();const f=PACK_FILES.vision[el.dataset.key][0].file.replace(/\.gguf$/i,'');const m=models.find(x=>x.name===f);if(m){choose(m.path);toast(pretty(m)+' selected')}},installed:()=>{tab='On this PC';openLibrary()},
 group:n=>{group=groups[n];openSettings();panel.scrollTop=0},
 cudaInstall:()=>{if(cudaJob)return;cudaJob={text:'Starting'};if(!settings.online){settings.autoOfflineCuda=true;setOnline(true)}send('cudaInstall');openSettings()},
 chooseTheme:n=>{settings.theme=['light','dark','system'][n];save();applyStyle();openSettings()},
 theme:()=>{settings.theme=isDark()?'light':'dark';save();applyStyle();if(page==='settings')openSettings()},
 resetSettings:()=>{if(busy)return toast('Wait for the reply to finish.');release();settings={...defaults,selected:settings.selected};save();chromeUI();openSettings()},
 temporary:()=>navigate(null,true),
 goOnline:()=>{setOnline(true);results=[];openLibrary()},
 tab:n=>{tab=libraryTabs[n];openLibrary()},
 preset:n=>{query=presets[n];repo='';fetchHub()},
 repo:n=>{repo=results[n].repo;versions=[];fetchHub();panel.scrollTop=0},
 results:()=>{hubSeq++;waiting=false;notice='';repo='';paintLibrary()},
 retryHub:fetchHub,
 getModel:n=>{
   const m=versions[n];
   if(!m||queue.some(x=>x.hash===m.hash))return;
   queue.push(m);save();startNext();renderDownloads();
 },
 pause:()=>{send('pause');progress.phase='Pausing…';renderDownloads()},
 resume:startNext,
 unqueue:n=>{if(n===0&&activeDownload)return;queue.splice(n,1);if(!n)progress={};save();applyStyle();renderDownloads()}
});
send('init');
setInterval(()=>{if(!document.hidden)send('memory')},6000);
