// Image studio (stable-diffusion.cpp) and Voice studio (sherpa-onnx). Everything runs on this PC.
const imageStyles=[
 ['None',''],['Photo','professional photograph, natural light, sharp focus, 35mm, high detail'],['Cinematic','cinematic film still, dramatic lighting, shallow depth of field, color graded'],
 ['Anime','anime illustration, clean line art, vibrant colors, studio quality'],['Digital art','digital painting, concept art, highly detailed, trending artstation'],
 ['Watercolor','soft watercolor painting, paper texture, delicate washes'],['Oil paint','oil painting on canvas, rich brush strokes, classical'],
 ['3D render','3D render, octane, soft studio lighting, subsurface scattering'],['Pixel art','pixel art, 16-bit, crisp pixels, limited palette'],
 ['Line art','black and white line art, ink drawing, clean outlines'],['Logo','minimal flat vector logo, simple shapes, centered, white background']
];
const studio={image:{pack:'',prompt:'',negative:'',style:0,size:0,steps:0,seed:-1,ref:null,strength:.6,busy:false,step:0,steps_total:0,phase:'',result:null,gallery:[]},
 voice:{pack:'',text:'',speaker:3,speed:1,busy:false,result:null}};
const imagePacks=()=>installedPacks.image.filter(p=>p.ready);
const voicePacks=()=>installedPacks.voice.filter(p=>p.ready);
function emptyStudio(kind){
 return '<div class="sheet studio-empty"><div class="pref"><i class="tile">'+icon(kind==='image'?'image':'wave')+'</i><span>No '+kind+' model yet<small>'+(kind==='image'?'Download SD-Turbo for pictures in seconds, or Z-Image Turbo for the best quality.':'Download Kokoro for natural voices. It is only 126 MB.')+'</small></span><button class="primary" data-action="libraryTab" data-key="'+(kind==='image'?'Image':'Voice')+'">'+icon('download')+' Get a model</button></div></div>';
}
function studioRef(data){
 shrink(data,1024).then(url=>{const img=new Image();img.onload=()=>{studio.image.ref={url,w:img.width,h:img.height};openImageStudio()};img.src=url}).catch(()=>toast('Could not read this image.'));
}
const range=(id,min,max,step,val)=>'<input type="range" id="'+id+'" min="'+min+'" max="'+max+'" step="'+step+'" value="'+val+'">';
function openImageStudio(){
 const s=studio.image,list=imagePacks();
 if(!list.some(p=>p.id===s.pack))s.pack=list[0]?.id||'';
 const pack=list.find(p=>p.id===s.pack),m=pack?.manifest||{},d=m.defaults||{};
 const sizes=(m.sizes||[512]).flatMap(n=>[[n,n,'Square'],[Math.round(n*1.333/64)*64,n,'Landscape'],[n,Math.round(n*1.333/64)*64,'Portrait']]).filter((v,i,a)=>a.findIndex(x=>x[0]===v[0]&&x[1]===v[1])===i);
 if(!sizes[s.size])s.size=0;
 const steps=s.steps||d.steps||8,r=s.result;
 let html='';
 if(!pack)html=emptyStudio('image');
 else html='<div class="studio">'+
  '<div class="studio-form sheet"><div class="pref"><span>Model<small>'+esc(packInfo.image[pack.id]?.desc||'')+'</small></span><button class="select-btn" data-action="studioPack" data-key="image"><span>'+esc(m.name||pack.id)+'</span>'+icon('down')+'</button></div>'+
  '<label class="pref vertical">'+(s.ref?'Describe the change or the new picture':'Describe the image')+'<textarea id="imgPrompt" rows="4" maxlength="4000" placeholder="'+(s.ref?'Turn it into a snowy winter evening':'A cozy reading nook by a rainy window, warm lamp light')+'">'+esc(s.prompt)+'</textarea></label>'+
  '<div class="pref vertical"><span>Style</span><div class="styles">'+imageStyles.map((x,i)=>'<button class="'+(i===s.style?'selected':'')+'" data-action="imgStyle" data-n="'+i+'">'+x[0]+'</button>').join('')+'</div></div>'+
  '<div class="pref vertical"><span>Reference image<small>Start from your own picture to edit or restyle it. Optional.</small></span><div class="refbox">'+
   (s.ref?'<img src="'+s.ref.url+'" alt="Reference"><span class="refmeta">'+s.ref.w+'×'+s.ref.h+'</span><button class="soft" data-action="refPick">'+icon('image')+' Change</button><button class="icon" data-action="refClear" title="Remove reference">'+icon('x')+'</button>':
   '<button class="refdrop" data-action="refPick">'+icon('image')+' Choose, paste or drop an image</button>')+'</div></div>'+
  (s.ref?'<label class="pref sub"><span>How much to change<small>Low keeps your picture, high follows the prompt.</small></span><output>'+Math.round(s.strength*100)+'%</output>'+range('imgStrength',.1,.95,.05,s.strength)+'</label>':'')+
  (m.negative?'<label class="pref vertical">Avoid<textarea id="imgNegative" rows="2" maxlength="1000" placeholder="blurry, low quality, extra fingers">'+esc(s.negative)+'</textarea></label>':'')+
  (s.ref?'':'<div class="pref"><span>Shape</span><div class="seg">'+sizes.map((z,i)=>'<button class="'+(i===s.size?'selected':'')+'" data-action="imgSize" data-n="'+i+'">'+z[2]+'<small>'+z[0]+'×'+z[1]+'</small></button>').join('')+'</div></div>')+
  '<label class="pref"><span>Steps<small>More steps add detail but take longer.</small></span><output>'+steps+'</output>'+range('imgSteps',1,d.steps>10?50:12,1,steps)+'</label>'+
  '<label class="pref"><span>Seed<small>Same seed and prompt give the same picture. −1 picks a new one.</small></span><input id="imgSeed" class="field" type="number" value="'+s.seed+'"></label>'+
  '<div class="studio-go">'+(s.busy?'<button class="soft" data-action="imgCancel">'+icon('x')+' Stop</button>':'')+'<button class="primary big'+(s.busy?' working':'')+'" data-action="imgGo"'+(s.busy?' disabled':'')+'>'+(s.busy?'<i class="spinner"></i> '+esc(s.phase||'Starting')+(s.steps_total?' · '+s.step+'/'+s.steps_total:''):icon('spark')+(s.ref?' Edit image':' Generate'))+'</button></div>'+
  (s.busy&&s.steps_total?'<progress value="'+s.step+'" max="'+s.steps_total+'"></progress>':'')+'</div>'+
  '<div class="studio-out">'+(r?'<figure class="result"><img src="'+r.data+'" alt="'+esc(r.prompt||'Generated image')+'"><figcaption><span>'+(r.width?esc(r.width+'×'+r.height):'')+'</span><button class="soft" data-action="imgEdit">'+icon('pen')+' Edit this</button><button class="soft" data-action="imgSave">'+icon('download')+' Save</button><button class="soft" data-action="imgUse">'+icon('chat')+' Ask about it</button></figcaption></figure>':
   '<div class="result placeholder'+(s.busy?' busy':'')+'"><i>'+icon('image')+'</i><span>'+(s.busy?'Painting your image…':'Your image appears here')+'</span></div>')+
  (s.gallery.length?'<div class="subline"><span>Recent</span><button class="soft" data-action="revealMedia" data-key="image">'+icon('folder')+' Open folder</button></div><div class="gallery">'+s.gallery.map((g,i)=>'<img src="'+g.data+'" data-n="'+i+'" alt="">').join('')+'</div>':'')+
  '</div></div>';
 showPage('imageStudio','Image studio','<p>Create or edit pictures from a description. Generation runs on this PC and works offline.</p>'+html);
 const bind=(id,fn)=>{const el=$('#'+id);if(el)el.oninput=()=>fn(el)};
 bind('imgPrompt',el=>s.prompt=el.value);bind('imgNegative',el=>s.negative=el.value);
 bind('imgSteps',el=>{s.steps=+el.value;el.previousElementSibling.textContent=el.value});
 bind('imgStrength',el=>{s.strength=+el.value;el.previousElementSibling.textContent=Math.round(s.strength*100)+'%'});
 bind('imgSeed',el=>s.seed=parseInt(el.value||'-1'));
 const p=$('#imgPrompt');if(p){p.onkeydown=e=>{if(e.key==='Enter'&&e.ctrlKey)actions.imgGo()};p.onpaste=e=>{const f=[...e.clipboardData.items].find(i=>i.type.startsWith('image/'))?.getAsFile();if(f){e.preventDefault();const rd=new FileReader();rd.onload=()=>studioRef(rd.result);rd.readAsDataURL(f)}}}
 studio.image.sizes=sizes;
}
function openVoiceStudio(){
 const s=studio.voice,list=voicePacks();
 if(!list.some(p=>p.id===s.pack))s.pack=list[0]?.id||'';
 const pack=list.find(p=>p.id===s.pack),m=pack?.manifest||{},spk=m.speakers||[[0,'Default','']];
 if(!spk.some(v=>v[0]===s.speaker))s.speaker=spk[0][0];
 const cur=spk.find(v=>v[0]===s.speaker);
 let html='';
 if(!pack)html=emptyStudio('voice');
 else html='<div class="studio">'+
  '<div class="studio-form sheet"><div class="pref"><span>Model</span><button class="select-btn" data-action="studioPack" data-key="voice"><span>'+esc(m.name||pack.id)+'</span>'+icon('down')+'</button></div>'+
  '<div class="pref"><span>Voice<small>'+esc(cur?.[2]||'')+'</small></span><button class="select-btn" data-action="voicePick"><span>'+esc(cur?.[1]||'Voice')+'</span>'+icon('down')+'</button></div>'+
  '<label class="pref vertical">Text to speak<textarea id="ttsText" rows="6" maxlength="5000" placeholder="Type or paste what Mote should say.">'+esc(s.text)+'</textarea></label>'+
  '<label class="pref"><span>Speed</span><output>'+s.speed.toFixed(2)+'×</output>'+range('ttsSpeed',.6,1.6,.05,s.speed)+'</label>'+
  '<div class="studio-go"><button class="soft" data-action="ttsLast"'+(current?.messages.some(x=>x.role==='assistant'&&x.content)?'':' disabled')+'>'+icon('chat')+' Use last reply</button><button class="primary big'+(s.busy?' working':'')+'" data-action="ttsGo"'+(s.busy?' disabled':'')+'>'+(s.busy?'<i class="spinner"></i> Speaking…':icon('wave')+' Generate speech')+'</button></div></div>'+
  '<div class="studio-out">'+(s.result?'<div class="sheet audio-card"><div class="pref"><span>'+esc(s.result.text.slice(0,90))+(s.result.text.length>90?'…':'')+'<small>'+esc(cur?.[1]||'')+'</small></span></div>'+
   '<div class="player" id="player"><button class="play" data-action="playPause" title="Play">'+icon('play')+'</button><canvas></canvas><time>0:00 / 0:00</time><audio src="'+s.result.data+'" preload="auto"></audio></div>'+
   '<div class="subline"><button class="soft" data-action="ttsSave">'+icon('download')+' Save WAV</button><button class="soft" data-action="revealMedia" data-key="audio">'+icon('folder')+' Open folder</button></div></div>':
   '<div class="result placeholder audio'+(s.busy?' busy':'')+'"><i>'+icon('wave')+'</i><span>'+(s.busy?'Generating speech…':'Your audio appears here')+'</span></div>')+'</div></div>';
 showPage('voiceStudio','Voice studio','<p>Turn text into natural speech. Runs on this PC and works offline.</p>'+html);
 const t=$('#ttsText');if(t){t.oninput=()=>s.text=t.value;t.onkeydown=e=>{if(e.key==='Enter'&&e.ctrlKey)actions.ttsGo()}}
 const sp=$('#ttsSpeed');if(sp)sp.oninput=()=>{s.speed=+sp.value;sp.previousElementSibling.textContent=s.speed.toFixed(2)+'×'};
 if(s.result)setupPlayer($('#player'),s.result.data,s.autoplay);s.autoplay=false;
}
// A small audio player: waveform drawn from the decoded WAV, click to seek.
function setupPlayer(root,data,autoplay){
 const audio=root.querySelector('audio'),canvas=root.querySelector('canvas'),time=root.querySelector('time'),btn=root.querySelector('.play');
 let peaks=[];
 const fmt=t=>isFinite(t)?Math.floor(t/60)+':'+String(Math.floor(t%60)).padStart(2,'0'):'0:00';
 const draw=()=>{
  const dpr=devicePixelRatio||1,w=canvas.clientWidth,h=canvas.clientHeight;
  if(!w)return;
  canvas.width=w*dpr;canvas.height=h*dpr;const g=canvas.getContext('2d');g.scale(dpr,dpr);
  const bars=Math.max(20,Math.floor(w/4)),pos=audio.duration?audio.currentTime/audio.duration:0,cs=getComputedStyle(document.documentElement);
  const grad=g.createLinearGradient(0,0,w,0);grad.addColorStop(0,'#4f9dff');grad.addColorStop(1,'#9d63ff');
  for(let i=0;i<bars;i++){
   const v=peaks.length?peaks[Math.floor(i/bars*peaks.length)]:.15,bh=Math.max(3,v*(h-6));
   g.fillStyle=i/bars<pos?grad:(cs.getPropertyValue('--muted').trim()||'#888')+'55';
   g.beginPath();g.roundRect(i*4,(h-bh)/2,2.5,bh,2);g.fill();
  }
  time.textContent=fmt(audio.currentTime)+' / '+fmt(audio.duration);
 };
 try{
  const bin=atob(data.split(',')[1]),buf=new Uint8Array(bin.length);for(let i=0;i<bin.length;i++)buf[i]=bin.charCodeAt(i);
  new AudioContext().decodeAudioData(buf.buffer).then(a=>{const ch=a.getChannelData(0),n=200,step=Math.floor(ch.length/n);let max=0;
   peaks=Array.from({length:n},(_,i)=>{let m=0;for(let j=i*step;j<(i+1)*step;j+=8)m=Math.max(m,Math.abs(ch[j]||0));max=Math.max(max,m);return m});peaks=peaks.map(p=>p/(max||1));draw()}).catch(()=>{});
 }catch{}
 const tick=()=>{draw();if(!audio.paused)requestAnimationFrame(tick)};
 audio.onplay=()=>{btn.innerHTML=icon('pause');btn.title='Pause';tick()};
 audio.onpause=audio.onended=()=>{btn.innerHTML=icon('play');btn.title='Play';draw()};
 audio.onloadedmetadata=draw;
 canvas.onclick=e=>{if(!audio.duration)return;const r=canvas.getBoundingClientRect();audio.currentTime=(e.clientX-r.left)/r.width*audio.duration;draw()};
 root.player=audio;
 if(autoplay)audio.play().catch(()=>{});
 draw();
}
function studioEvent(e){
 const s=studio.image,v=studio.voice;
 switch(e.type){
 case 'packs':installedPacks=e.packs||installedPacks;if(page==='imageStudio')openImageStudio();else if(page==='voiceStudio')openVoiceStudio();else if(page==='models')paintLibrary();return true;
 case 'gallery':s.gallery=e.items||[];if(page==='imageStudio')openImageStudio();return true;
 case 'imageProgress':if(e.steps){s.step=e.step;s.steps_total=e.steps}if(e.phase)s.phase=e.phase;if(page==='imageStudio')openImageStudio();return true;
 case 'imageDone':s.busy=false;s.result=e;s.gallery=[{path:e.path,data:e.data},...s.gallery].slice(0,24);if(page==='imageStudio')openImageStudio();else toast('Image ready in Image studio');return true;
 case 'imageError':s.busy=false;if(e.error!=='Stopped')toast(e.error);if(page==='imageStudio')openImageStudio();return true;
 case 'voiceGenDone':v.busy=false;v.result=e;v.autoplay=true;if(page==='voiceStudio')openVoiceStudio();else toast('Speech ready in Voice studio');return true;
 case 'voiceGenError':v.busy=false;toast(e.error);if(page==='voiceStudio')openVoiceStudio();return true;
 }
 return false;
}
Object.assign(actions,{
 imageStudio:()=>{send('packs');send('gallery');openImageStudio()},
 voiceStudio:()=>{send('packs');openVoiceStudio()},
 studioPack:(_,el)=>{const kind=el.dataset.key,list=kind==='image'?imagePacks():voicePacks(),st=studio[kind];
  openMenu(el,[...list.map(p=>({value:p.id,label:p.manifest.name||p.id,sub:packInfo[kind][p.id]?.tag||'',selected:p.id===st.pack})),{sep:true},{label:'Get more models',icon:'download',action:true}],it=>{if(it.action)return actions.libraryTab(0,{dataset:{key:kind==='image'?'Image':'Voice'}});st.pack=it.value;st.steps=0;kind==='image'?openImageStudio():openVoiceStudio()},{width:260})},
 imgSize:n=>{studio.image.size=n;openImageStudio()},
 imgStyle:n=>{studio.image.style=n;openImageStudio()},
 refPick:()=>send('attach'),
 refClear:()=>{studio.image.ref=null;openImageStudio()},
 imgEdit:()=>{const r=studio.image.result;if(r)studioRef(r.data)},
 imgGo:()=>{
  const s=studio.image,pack=imagePacks().find(p=>p.id===s.pack);if(!pack||s.busy)return;
  if(!s.prompt.trim())return toast(s.ref?'Describe what to change.':'Describe the image first.');
  const d=pack.manifest.defaults||{};
  let [w,h]=s.sizes[s.size]||[512,512];
  if(s.ref){const base=Math.max(...(pack.manifest.sizes||[512])),k=base/Math.max(s.ref.w,s.ref.h);w=Math.max(256,Math.round(s.ref.w*k/64)*64);h=Math.max(256,Math.round(s.ref.h*k/64)*64)}
  const style=imageStyles[s.style][1],prompt=s.prompt.trim()+(style?', '+style:'');
  Object.assign(s,{busy:true,step:0,steps_total:0,phase:'Loading model'});
  send('image',{gpu:settings.gpu,request:{pack:s.pack,prompt,negative:s.negative,width:w,height:h,steps:s.steps||d.steps,cfg:d.cfg,sampler:d.sampler,seed:s.seed,init:s.ref?.url,strength:s.strength}});
  openImageStudio();
 },
 imgCancel:()=>send('imageCancel'),
 imgSave:()=>studio.image.result&&send('saveMedia',{path:studio.image.result.path}),
 imgUse:()=>{const r=studio.image.result;if(!r)return;navigate();images=[{name:'Generated image',url:r.data}];input.value='Describe this image.';resize();chromeUI();input.focus()},
 revealMedia:(_,el)=>send('revealMedia',{kind:el.dataset.key}),
 voicePick:(_,el)=>{const s=studio.voice,pack=voicePacks().find(p=>p.id===s.pack);const spk=pack?.manifest.speakers||[];
  openMenu(el,spk.map(v=>({value:v[0],label:v[1],sub:v[2],icon:'wave',selected:v[0]===s.speaker})),it=>{s.speaker=it.value;openVoiceStudio()},{width:260})},
 ttsGo:()=>{
  const s=studio.voice,pack=voicePacks().find(p=>p.id===s.pack);if(!pack||s.busy)return;
  if(!s.text.trim())return toast('Type something to say.');
  const spk=(pack.manifest.speakers||[]).find(v=>v[0]===s.speaker);
  s.busy=true;send('speak',{request:{pack:s.pack,text:s.text,speaker:s.speaker,speed:s.speed,lexicon:spk?.[3]||''}});openVoiceStudio();
 },
 playPause:()=>{const a=$('#player')?.player;if(a)a.paused?a.play():a.pause()},
 ttsLast:()=>{const m=current?.messages.findLast(x=>x.role==='assistant'&&x.content);if(!m)return;studio.voice.text=m.content.replace(/```[\s\S]*?```/g,' ').replace(/[#*_`>|]/g,'').slice(0,5000);openVoiceStudio()},
 ttsSave:()=>studio.voice.result&&send('saveMedia',{path:studio.voice.result.path})
});
document.addEventListener('click',e=>{const g=e.target.closest('.gallery img');if(g){const it=studio.image.gallery[+g.dataset.n];if(it){studio.image.result={...it,prompt:'',width:'',height:''};openImageStudio()}}});
