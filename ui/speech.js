// Speech: audio datasets with transcripts, and Whisper fine-tuning for voice input. All on this PC.
const SP_TAB='Speech';
const sp={ready:false,bases:[],sets:[],id:'',set:null,filter:'all',page:0,saveTimer:0,setup:null,imports:null,draft:null,rec:null,run:null,done:null,
 job:{size:'tiny',epochs:5,lr:1e-5,freeze:false,name:''},playing:'',audio:null,asked:false};
const SP_PAGE=40;
const spLangs=()=>voiceLanguages.filter(([k])=>k!=='auto');
const spHas=c=>!!c.text?.trim();
const spDur=s=>s==null?'':s<60?s.toFixed(1)+' s':Math.floor(s/60)+':'+String(Math.round(s%60)).padStart(2,'0');
const spTotal=set=>set.clips.reduce((a,c)=>a+(c.secs||0),0);
function spSaveSoon(){clearTimeout(sp.saveTimer);sp.saveTimer=setTimeout(spFlush,400)}
function spFlush(){clearTimeout(sp.saveTimer);if(!sp.set)return;sp.set.updated=Date.now();send('spSave',{id:sp.id,data:sp.set})}
function speechPanel(){
 if(!sp.asked){sp.asked=true;send('spStatus')}
 return sp.set?spEditor():spList();
}
function spSetupCard(){
 const s=sp.setup,tiny=sp.bases.find(b=>b.size==='tiny');
 if(s?.running)return '<div class="pref"><i class="spinner"></i><span>Setting up speech training<small>'+esc(s.text||'Starting')+'</small></span></div><progress></progress>';
 if(sp.ready&&tiny?.ready)return '<div class="pref"><i class="tile">'+icon('check')+'</i><span>Speech training is ready<small>Fine-tunes OpenAI Whisper (MIT) on your clips and saves a whisper.cpp model for voice input. Runs offline.'+(sp.bases.some(b=>!b.ready)?' Whisper Base is a 290 MB extra download for higher accuracy.':'')+'</small></span>'+(sp.bases.some(b=>!b.ready)?'<button class="soft" data-action="spSetup" data-key="base">'+icon('download')+' Get Base</button>':'')+'</div>';
 return '<div class="pref warn"><i class="tile">'+icon('download')+'</i><span>One-time setup for speech training<small>Adding clips, recording and drafting transcripts work now. Training needs Python with PyTorch'+(vis.ready?' (already installed)':' (about 1 GB, shared with YOLO)')+', Hugging Face Transformers and Whisper Tiny: about '+(vis.ready?'200 MB':'1.2 GB')+', downloaded once. Afterwards everything works offline.'+(s?.error?'<br><b>Last try failed:</b> '+esc(s.error):'')+'</small></span><button class="primary" data-action="spSetup" data-key="tiny">'+icon('download')+' Set up</button></div>';
}
function spList(){
 const cards=sp.sets.map(d=>'<div class="pack"><div class="pack-top"><b>'+esc(d.name||'Untitled')+'</b><em>'+esc((spLangs().find(l=>l[0]===d.lang)||['',d.lang||''])[1])+'</em></div><p>'+d.clips+' clips · '+spDur(d.secs||0)+' of audio · '+d.transcribed+' with transcripts</p><div class="pack-foot"><span>'+(d.updated?new Date(d.updated).toLocaleDateString():'')+'</span><span><button class="icon" title="Delete dataset" data-action="spDelete" data-key="'+esc(d.id)+'">'+icon('x')+'</button><button class="soft" data-action="spOpen" data-key="'+esc(d.id)+'">Open</button></span></div></div>').join('');
 const mine=whisper.map(w=>'<div class="pref"><i class="tile">'+icon('mic')+'</i><span>'+esc(w.name)+'<small>'+fmtSize(w.size)+(w.path===(settings.voiceModel||whisper[0]?.path)?' · used for voice input':'')+'</small></span>'+(w.path===(settings.voiceModel||whisper[0]?.path)?'<span class="muted">'+icon('check')+' In use</span>':'<button class="soft" data-action="spUseModel" data-key="'+esc(w.path)+'">Use for voice input</button>')+'</div>').join('');
 return '<div class="sheet">'+spSetupCard()+'</div>'+
  '<div class="sheet"><div class="pref"><i class="tile">'+icon('info')+'</i><span>Make a small speech model that knows your voice<small>Record or add a few hours of your own speech with correct transcripts. Mote fine-tunes Whisper Tiny (75 MB) or Base (148 MB) on it and measures the word error rate before and after on clips it did not train on. On your own voice, accent, names and vocabulary a tuned small model can beat much larger general models; on other speakers it stays a small model.</small></span></div></div>'+
  '<div class="subline"><span>Speech datasets</span><button class="primary" data-action="spCreate">'+icon('plus')+' New dataset</button></div>'+
  (cards?'<div class="packs">'+cards+'</div>':'<div class="sheet"><div class="pref"><i class="tile">'+icon('wave')+'</i><span>No speech datasets yet<small>Create one, then record clips or add audio and video files. Long files are split into clips of up to 30 seconds.</small></span></div></div>')+
  '<div class="subline"><span>Whisper models for voice input</span></div><div class="sheet">'+(mine||'<div class="pref"><span>No Whisper models found</span></div>')+'</div>';
}
function spRows(){
 const s=sp.set;return s.clips.map((c,i)=>[c,i]).filter(([c])=>sp.filter==='all'||(sp.filter==='todo'?!spHas(c):sp.filter==='auto'?c.auto:spHas(c)));
}
function spEditor(){
 const s=sp.set,rows=spRows(),pages=Math.max(1,Math.ceil(rows.length/SP_PAGE));
 sp.page=Math.min(sp.page,pages-1);
 const slice=rows.slice(sp.page*SP_PAGE,(sp.page+1)*SP_PAGE),done=s.clips.filter(spHas).length,secs=spTotal(s);
 const I=sp.imports,D=sp.draft,R=sp.rec,T=sp.run,F=sp.done,j=sp.job;
 const lang=(spLangs().find(l=>l[0]===s.lang)||spLangs()[0])[1];
 const filterName={all:'All clips',todo:'Needs a transcript',auto:'Drafted, check them',done:'Has a transcript'}[sp.filter];
 const base=sp.bases.find(b=>b.size===j.size);
 if(!j.name)j.name=(s.name||'my-voice').toLowerCase().replace(/[^\w-]+/g,'-')+'-'+j.size;
 const est=Math.max(60,done*j.epochs*(j.size==='base'?0.9:0.3)*(j.freeze?0.6:1)+Math.max(4,done/10)*2*(j.size==='base'?1.5:0.6));
 const train=!sp.ready?'':'<div class="sheet"><div class="pref"><i class="tile">'+icon('cap')+'</i><span>Train a speech model<small>'+done+' clips ('+spDur(s.clips.filter(spHas).reduce((a,c)=>a+(c.secs||0),0))+') × '+j.epochs+' epochs takes '+fmtTime(est)+' on this PC. One hour of speech or more gives clear gains. 10% of clips are held back to measure accuracy.</small></span></div>'+
  (T?'<div class="pref"><i class="spinner"></i><span>'+(T.kind==='eval'?(T.phase==='before'?'Testing the original model':'Testing the trained model')+' · '+T.done+'/'+T.total:T.kind==='step'?'Epoch '+T.epoch+' of '+T.epochs+' · step '+T.step+'/'+T.steps:T.kind==='result'||T.kind==='converted'?'Saving for whisper.cpp':'Loading Whisper')+
   '<small>'+(T.baseline!=null?'Original word error rate '+(T.baseline*100).toFixed(1)+'%':'')+(T.loss!=null?' · loss '+T.loss.toFixed(3):'')+'</small></span><button class="soft" data-action="spStop">'+icon('x')+' Stop</button></div>'+
   (T.kind==='step'?'<progress value="'+((T.epoch-1)*T.steps+T.step)+'" max="'+(T.epochs*T.steps)+'"></progress>':'<progress></progress>'):
  '<div class="pref"><span>Start from<small>'+esc(base?.label||'')+'</small></span><button class="select-btn" data-action="spOpt" data-key="size"><span>'+(j.size==='base'?'Whisper Base':'Whisper Tiny')+(base&&!base.ready?' · download':'')+'</span>'+icon('down')+'</button></div>'+
  '<div class="pref"><span>Epochs<small>Passes over your clips. 3 to 10 is typical.</small></span><button class="select-btn" data-action="spOpt" data-key="epochs"><span>'+j.epochs+' epochs</span>'+icon('down')+'</button></div>'+
  '<label class="pref"><span>Faster training<small>Train only the decoder. About 40% faster; learns vocabulary and spelling well, accents a little less.</small></span><input role="switch" type="checkbox" id="spFreeze" '+(j.freeze?'checked':'')+'></label>'+
  '<label class="pref"><span>Model name</span><input id="spName" class="field wide" maxlength="60" value="'+esc(j.name)+'"></label>'+
  '<div class="studio-go">'+(base&&!base.ready?'<button class="primary big" data-action="spSetup" data-key="'+j.size+'">'+icon('download')+' Download Whisper '+(j.size==='base'?'Base':'Tiny')+'</button>':'<button class="primary big" data-action="spTrain"'+(done<4?' disabled title="Transcribe at least 4 clips"':'')+'>'+icon('cap')+' Start training</button>')+'</div>')+
  (F?'<div class="pref'+(F.error?' warn':'')+'"><i class="tile">'+icon(F.error?'alert':'check')+'</i><span>'+(F.error?esc(F.error):'Word error rate '+(F.before*100).toFixed(1)+'% → '+(F.after*100).toFixed(1)+'% on held-back clips')+'<small>'+(F.error?'':(F.after<F.before?'The trained model makes '+Math.round((1-F.after/Math.max(F.before,1e-9))*100)+'% fewer word errors on your speech. ':'No improvement on the held-back clips. Add more clips or epochs. ')+'Saved as '+esc(F.path.split(/[\\/]/).pop())+'.')+'</small>'+
   (F.examples?.length?'<small class="sp-ex">'+F.examples.slice(0,3).map(x=>'<b>Said:</b> '+esc(x.text)+'<br><b>Heard:</b> '+esc(x.heard)).join('<br><br>')+'</small>':'')+'</span>'+(F.error?'':'<button class="primary" data-action="spUseModel" data-key="'+esc(F.path)+'">'+icon('mic')+' Use for voice input</button>')+'</div>':'')+'</div>';
 return '<button class="return" data-action="spBack">'+icon('back')+' All speech datasets</button>'+
 '<div class="sheet"><label class="pref"><span>Name</span><input id="spSetName" class="field wide" maxlength="80" value="'+esc(s.name)+'"></label>'+
 '<div class="pref"><span>Language<small>The language spoken in these clips.</small></span><button class="select-btn" data-action="spLang"><span>'+esc(lang)+'</span>'+icon('down')+'</button></div></div>'+
 '<div class="subline"><span>'+s.clips.length+' clips · '+spDur(secs)+' · '+done+' with transcripts</span><span class="row-btns">'+
  '<button class="select-btn" data-action="spFilter"><span>'+esc(filterName)+'</span>'+icon('down')+'</button>'+
  (D?'<button class="soft" data-action="spDraftStop">'+icon('x')+' Stop · '+D.done+'/'+D.total+'</button>':'<button class="soft" data-action="spDraft" title="Write a first transcript for clips without one, using the Whisper model on this PC">'+icon('spark')+' Draft transcripts</button>')+
  (R?'<button class="primary sp-rec" data-action="spRecStop"><i class="sp-level" style="--l:'+(R.level||0)+'"></i>'+(R.state==='transcribing'?'Transcribing…':'Stop recording')+'</button>':'<button class="soft" data-action="spRecord" title="Record one clip with your microphone. Recording stops after a pause or 29 seconds.">'+icon('mic')+' Record</button>')+
  '<button class="primary" data-action="spAdd"'+(I?' disabled':'')+'>'+icon('plus')+' Add audio or video</button></span></div>'+
 (I?'<div class="sheet"><div class="pref"><i class="spinner"></i><span>Adding '+esc(I.name||'')+'<small>'+I.done+' clips added · decoding and splitting audio</small></span></div></div>':'')+
 (D?'<progress value="'+D.done+'" max="'+D.total+'"></progress>':'')+
 '<div class="sheet ds-table sp-table"><div class="ds-row ds-head"><span></span><span>Transcript</span><span>Length</span><span></span></div>'+
 (slice.length?slice.map(([c,i])=>'<div class="ds-row" data-row="'+i+'"><button class="icon sp-play'+(sp.playing===c.file?' on':'')+'" data-action="spPlay" data-n="'+i+'" title="Play">'+icon(sp.playing===c.file?'pause':'play')+'</button><textarea data-n="'+i+'" rows="2" placeholder="Type exactly what is said">'+esc(c.text||'')+'</textarea><span class="ds-n">'+spDur(c.secs)+(c.auto?'<br><em class="sp-auto">draft</em>':'')+'</span><button class="icon" title="Delete clip" data-action="spClipDrop" data-n="'+i+'">'+icon('x')+'</button></div>').join(''):
  '<div class="pref"><span>'+(s.clips.length?'No clips match this filter':'No clips yet')+'<small>Record clips, or add audio (WAV, MP3, M4A, OGG) and video (MP4, WebM) files.</small></span></div>')+'</div>'+
 (pages>1?'<div class="subline"><span>Page '+(sp.page+1)+' of '+pages+'</span><span class="row-btns"><button class="soft" data-action="spPage" data-n="-1"'+(sp.page?'':' disabled')+'>Previous</button><button class="soft" data-action="spPage" data-n="1"'+(sp.page<pages-1?'':' disabled')+'>Next</button></span></div>':'')+
 '<div class="sheet">'+spSetupCard()+'</div>'+train;
}
function paintSpeech(){if(page==='training'&&train.tab===SP_TAB)paintTraining()}
function bindSpeech(){
 const on=(id,ev,fn)=>{const el=$('#'+id);if(el)el[ev]=e=>fn(el,e)};
 on('spSetName','oninput',el=>{sp.set.name=el.value;spSaveSoon()});
 on('spName','oninput',el=>sp.job.name=el.value);
 on('spFreeze','onchange',el=>{sp.job.freeze=el.checked;paintSpeech()});
 panel.querySelectorAll('.sp-table textarea').forEach(t=>t.oninput=()=>{const c=sp.set.clips[+t.dataset.n];c.text=t.value;delete c.auto;spSaveSoon()});
 const add=panel.querySelector('[data-action=spAdd]');
 if(add){add.ondragover=e=>e.preventDefault();add.ondrop=e=>{e.preventDefault();spImport([...e.dataTransfer.files])}}
}
// Decode any audio or video file to 16 kHz mono, then split it into clips of up to 28 seconds at quiet points.
async function spDecode(file){
 const ctx=new AudioContext();
 try{
  const audio=await ctx.decodeAudioData(await file.arrayBuffer());
  const off=new OfflineAudioContext(1,Math.max(1,Math.ceil(audio.duration*16000)),16000);
  const src=off.createBufferSource();src.buffer=audio;src.connect(off.destination);src.start();
  return (await off.startRendering()).getChannelData(0);
 }finally{ctx.close()}
}
function spSplit(pcm){
 const R=16000,win=R*0.25,out=[];
 const rms=(a,b)=>{let s=0;for(let i=a;i<b;i++)s+=pcm[i]*pcm[i];return Math.sqrt(s/Math.max(1,b-a))};
 let start=0;
 while(start<pcm.length){
  let end=Math.min(pcm.length,start+28*R);
  if(end<pcm.length){
   let best=end,quiet=Infinity;
   for(let t=start+10*R;t+win<=end;t+=win/2){const q=rms(t,t+win);if(q<quiet){quiet=q;best=t+win/2}}
   end=Math.floor(best);
  }
  if(end-start>R*0.6&&rms(start,end)>0.004)out.push(pcm.subarray(start,end));
  start=end;
 }
 return out;
}
function spWav(pcm){
 const buf=new ArrayBuffer(44+pcm.length*2),v=new DataView(buf),w=(o,s)=>[...s].forEach((c,i)=>v.setUint8(o+i,c.charCodeAt(0)));
 w(0,'RIFF');v.setUint32(4,36+pcm.length*2,true);w(8,'WAVEfmt ');v.setUint32(16,16,true);v.setUint16(20,1,true);v.setUint16(22,1,true);
 v.setUint32(24,16000,true);v.setUint32(28,32000,true);v.setUint16(32,2,true);v.setUint16(34,16,true);w(36,'data');v.setUint32(40,pcm.length*2,true);
 for(let i=0;i<pcm.length;i++)v.setInt16(44+i*2,Math.max(-1,Math.min(1,pcm[i]))*32767,true);
 const bytes=new Uint8Array(buf);let bin='';
 for(let i=0;i<bytes.length;i+=32768)bin+=String.fromCharCode.apply(null,bytes.subarray(i,i+32768));
 return 'data:audio/wav;base64,'+btoa(bin);
}
let spSeq=0;
const spFile=()=>Date.now().toString(36)+'-'+(spSeq++).toString(36)+'.wav';
async function spImport(files){
 files=files.filter(f=>/^(audio|video)\//.test(f.type)||/\.(wav|mp3|m4a|aac|ogg|opus|flac|webm|mp4|mov|mkv)$/i.test(f.name));
 if(!files.length)return toast('Choose audio or video files.');
 sp.imports={done:0,name:''};let failed=0;
 for(const f of files){
  sp.imports.name=f.name;paintSpeech();
  try{
   for(const part of spSplit(await spDecode(f))){
    const file=spFile();send('spAdd',{id:sp.id,file,data:spWav(part)});
    sp.set.clips.push({file,text:'',secs:+(part.length/16000).toFixed(2),source:f.name});sp.imports.done++;
    if(sp.imports.done%10===0)paintSpeech();
   }
  }catch{failed++}
 }
 const n=sp.imports.done;sp.imports=null;spFlush();paintSpeech();
 toast(n+' clip'+(n===1?'':'s')+' added'+(failed?' · '+failed+' file'+(failed>1?'s':'')+' could not be read':''));
}
function spEvent(e){
 switch(e.type){
 case 'spStatus':sp.ready=e.ready;sp.bases=e.bases||[];sp.sets=e.sets||[];paintSpeech();return true;
 case 'spSets':sp.sets=e.sets||[];paintSpeech();return true;
 case 'spSet':if(e.data&&e.id===sp.wantOpen){sp.wantOpen='';sp.id=e.id;sp.set={lang:'en',clips:[],...e.data};sp.filter='all';sp.page=0;sp.done=null;sp.job.name='';paintSpeech()}return true;
 case 'spAudio':
  if(e.file!==sp.playing||!e.data)return true;
  sp.audio=new Audio(e.data);sp.audio.onended=()=>{sp.playing='';sp.audio=null;paintSpeech()};sp.audio.play();return true;
 case 'spDraft':{
  const c=sp.set?.clips.find(x=>x.file===e.file);if(sp.draft)sp.draft.done=e.done;
  if(c&&!spHas(c)&&e.text){c.text=e.text;c.auto=true}
  if(e.done%3===0||e.done===e.total){spSaveSoon();paintSpeech()}return true;
 }
 case 'spDraftDone':{const D=sp.draft;sp.draft=null;spFlush();toast(e.error||(D?D.done+' clips drafted. Check and correct them before training.':'Done'));paintSpeech();return true}
 case 'spLevel':if(sp.rec){sp.rec.level=e.level;const el=panel.querySelector('.sp-level');if(el)el.style.setProperty('--l',e.level)}return true;
 case 'spState':if(sp.rec){sp.rec.state=e.state;paintSpeech()}return true;
 case 'spRecorded':
  if(sp.rec&&sp.set&&!e.error&&e.text!==undefined){sp.set.clips.unshift({file:e.file,text:e.text||'',auto:!!e.text,secs:sp.rec.started?+((Date.now()-sp.rec.started)/1000-2.5).toFixed(1):null});sp.filter='all';sp.page=0;spFlush()}
  if(e.error)toast(e.error);
  sp.rec=null;paintSpeech();return true;
 case 'spSetupDone':
  sp.setup=e.error?{error:e.error}:null;if(sp.autoOffline){sp.autoOffline=false;setOnline(false)}
  toast(e.error?'Speech setup failed':'Speech training is ready');send('spStatus');send('vStatus');paintSpeech();return true;
 case 'vSetupProgress':if(sp.setup?.running){sp.setup.text=e.text;const el=panel.querySelector('.pref .spinner+span small');if(el&&train.tab===SP_TAB)el.textContent=e.text}return false;
 case 'spTrainProgress':
  sp.run={...sp.run,...e};
  if(e.kind==='baseline')sp.run.baseline=e.wer;
  paintSpeech();return true;
 case 'spTrainDone':sp.run=null;sp.done=e.cancelled?null:e;toast(e.error?(e.cancelled?'Training stopped':'Training failed'):'Your speech model is ready');send('whisperList');paintSpeech();return true;
 case 'whisperModels':whisper=e.models||[];paintSpeech();return true;
 }
 return false;
}
Object.assign(actions,{
 spSetup:(_,el)=>{if(sp.setup?.running)return;sp.setup={running:true,text:'Starting'};if(!settings.online){sp.autoOffline=true;setOnline(true)}send('spSetup',{size:el.dataset.key||'tiny'});paintSpeech()},
 spCreate:()=>{const id=dsId();sp.id=id;sp.set={name:'My voice',lang:settings.voiceLang&&settings.voiceLang!=='auto'?settings.voiceLang:'en',clips:[],updated:Date.now()};sp.done=null;sp.job.name='';spFlush();sp.sets.unshift({id,name:sp.set.name,clips:0,transcribed:0,secs:0});paintSpeech()},
 spOpen:(_,el)=>{sp.wantOpen=el.dataset.key;send('spLoad',{id:el.dataset.key})},
 spBack:()=>{spFlush();sp.audio?.pause();sp.audio=null;sp.playing='';sp.set=null;sp.id='';send('spStatus');paintSpeech()},
 spDelete:(_,el)=>{const d=sp.sets.find(x=>x.id===el.dataset.key);sp.delId=el.dataset.key;modal('Delete speech dataset?','<p>This permanently removes “'+esc(d?.name||'')+'” and its '+(d?.clips||0)+' recordings from this PC.</p>'+buttons('spDeleteYes','Delete'))},
 spDeleteYes:()=>{dismiss();send('spRemove',{id:sp.delId})},
 spLang:(_,el)=>openMenu(el,spLangs().map(([v,l])=>({value:v,label:l,selected:v===sp.set.lang})),it=>{sp.set.lang=it.value;spSaveSoon();paintSpeech()},{width:240,search:'Search languages'}),
 spFilter:(_,el)=>openMenu(el,[['all','All clips'],['todo','Needs a transcript'],['auto','Drafted, check them'],['done','Has a transcript']].map(([v,l])=>({value:v,label:l,selected:v===sp.filter})),it=>{sp.filter=it.value;sp.page=0;paintSpeech()},{width:240}),
 spPage:n=>{sp.page+=n;paintSpeech();panel.scrollTop=0},
 spAdd:()=>{const inp=document.createElement('input');inp.type='file';inp.multiple=true;inp.accept='audio/*,video/*';inp.onchange=()=>spImport([...inp.files]);inp.click()},
 spPlay:n=>{
  const c=sp.set.clips[n];sp.audio?.pause();sp.audio=null;
  if(sp.playing===c.file){sp.playing='';paintSpeech();return}
  sp.playing=c.file;send('spAudio',{id:sp.id,file:c.file});paintSpeech();
 },
 spClipDrop:n=>{const c=sp.set.clips.splice(n,1)[0];send('spRemoveClip',{id:sp.id,file:c.file});spFlush();paintSpeech()},
 spDraft:()=>{
  const todo=spRows().filter(([c])=>!spHas(c)).map(([c])=>c.file);
  if(!todo.length)return toast('Every clip here already has a transcript.');
  if(!whisper.length)return toast('No Whisper model found in models\\whisper.');
  sp.draft={done:0,total:todo.length};spFlush();send('spDraft',{id:sp.id,files:todo,lang:sp.set.lang});paintSpeech();
 },
 spDraftStop:()=>{send('spDraftCancel');toast('Stopping after this clip')},
 spRecord:()=>{if(voiceState!=='idle')return toast('Voice input is busy.');const file=spFile();sp.rec={file,level:0,started:Date.now()};send('spRecord',{id:sp.id,file,lang:sp.set.lang});paintSpeech()},
 spRecStop:()=>send('voiceStop'),
 spOpt:(_,el)=>{
  const k=el.dataset.key,j=sp.job;
  const values={size:sp.bases.map(b=>[b.size,b.label+(b.ready?'':' · download')]),epochs:[1,3,5,8,10,15,20].map(n=>[n,n+' epochs'])}[k];
  openMenu(el,values.map(([v,l])=>({value:v,label:l,selected:v===j[k]})),it=>{j[k]=it.value;if(k==='size')j.name='';paintSpeech()},{width:k==='size'?360:200});
 },
 spTrain:()=>{
  if(sp.run)return;if(busy)return toast('Wait for the chat reply to finish.');
  spFlush();sp.done=null;sp.run={};release();
  const j=sp.job;setTimeout(()=>send('spTrain',{id:sp.id,size:j.size,epochs:j.epochs,lr:j.lr,freeze:j.freeze,name:j.name||'my-voice'}),500);paintSpeech();
 },
 spStop:()=>{send('vCancel');toast('Stopping…')},
 spUseModel:(_,el)=>{settings.voiceModel=el.dataset.key;save();toast('Voice input now uses '+el.dataset.key.split(/[\\/]/).pop());paintSpeech()}
});
