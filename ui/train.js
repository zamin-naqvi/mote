// Training: build and label datasets, teach a model by example instantly, or fine-tune its weights on this PC.
const train={tab:'Datasets',list:[],id:'',ds:null,filter:'all',page:0,saveTimer:0,
 job:{model:'',dataset:'',epochs:3,lr:1e-4,context:512,name:''},run:null,done:null,
 label:null,teach:null,pendingOpen:''};
const TRAIN_PAGE=30;
const VIS_TAB='Images & video';
const trainTabs=['Datasets','Fine-tune',VIS_TAB,'Speech'];
const dsNew=(name='New dataset')=>({name,labels:[],system:'',rows:[],updated:Date.now()});
const dsId=()=>Date.now().toString(36)+Math.random().toString(36).slice(2,7);
function dsSaveSoon(){
 clearTimeout(train.saveTimer);
 train.saveTimer=setTimeout(()=>{if(train.ds){train.ds.updated=Date.now();send('dsSave',{id:train.id,data:train.ds});const it=train.list.find(d=>d.id===train.id);if(it){it.rows=train.ds.rows.length;it.name=train.ds.name}}},500);
 if(train.id===settings.teach)train.teach=train.ds;
}
// Save right away, e.g. before leaving the editor or training.
function dsFlush(){
 clearTimeout(train.saveTimer);
 if(!train.ds)return;
 train.ds.updated=Date.now();send('dsSave',{id:train.id,data:train.ds});
}
function openTraining(){
 if(!page||page!=='training')send('dsList');
 paintTraining();
}
function paintTraining(){
 const body=train.tab==='Speech'?speechPanel():train.tab===VIS_TAB?visionPanel():train.tab==='Datasets'?(train.ds?datasetEditor():datasetList()):fineTunePanel();
 showPage('training','Training','<p>Teach models your own facts, style, labels, objects or voice. Your data never leaves this PC.</p><div class="subline">'+tabs(trainTabs,train.tab,'trainTab')+'</div>'+body);
 bindTraining();bindVision();bindSpeech();
}
function datasetList(){
 const cards=train.list.map(d=>'<div class="pack"><div class="pack-top"><b>'+esc(d.name||'Untitled')+'</b>'+(d.id===settings.teach?'<em>Used in chats</em>':'')+'</div><p>'+d.rows.toLocaleString()+' examples'+(d.labels?.length?' · '+d.labelled+' labelled · '+esc(d.labels.join(', ')):'')+'</p><div class="pack-foot"><span>'+(d.updated?new Date(d.updated).toLocaleDateString():'')+'</span><span><button class="icon" title="Delete dataset" data-action="dsDelete" data-key="'+esc(d.id)+'">'+icon('x')+'</button><button class="soft" data-action="dsOpen" data-key="'+esc(d.id)+'">Open</button></span></div></div>').join('');
 return '<div class="subline"><span>Your datasets</span><span class="row-btns"><button class="soft" data-action="dsFromChats">'+icon('chat')+' From chats</button><button class="soft" data-action="dsImport">'+icon('download')+' Import file</button><button class="primary" data-action="dsCreate">'+icon('plus')+' New dataset</button></span></div>'+
  (cards?'<div class="packs">'+cards+'</div>':'<div class="sheet"><div class="pref"><i class="tile">'+icon('book')+'</i><span>No datasets yet<small>A dataset is a list of examples: a prompt, the answer you want, and an optional label. Start empty, import CSV or JSONL, or turn your chats into examples.</small></span></div></div>')+
  '<div class="sheet"><div class="pref"><i class="tile">'+icon('zap')+'</i><span>Two ways to teach<small><b>Instant:</b> turn on “Use in chats” in a dataset and Mote shows the model your closest examples with every message. Works right away with any model.<br><b>Fine-tune:</b> changes the model itself. It runs on this PC, so it is slow and best for small models (0.5B to 1.5B).</small></span></div></div>';
}
function visibleRows(){
 const d=train.ds;return d.rows.map((r,i)=>[r,i]).filter(([r])=>train.filter==='all'||(train.filter==='unlabelled'?!r.label:train.filter==='noanswer'?!r.response?.trim():r.label===train.filter));
}
function datasetEditor(){
 const d=train.ds,rows=visibleRows(),pages=Math.max(1,Math.ceil(rows.length/TRAIN_PAGE));
 train.page=Math.min(train.page,pages-1);
 const slice=rows.slice(train.page*TRAIN_PAGE,(train.page+1)*TRAIN_PAGE);
 const filterName={all:'All examples',unlabelled:'Unlabelled',noanswer:'No answer yet'}[train.filter]||'Label: '+train.filter;
 const L=train.label;
 return '<button class="return" data-action="dsClose">'+icon('back')+' All datasets</button>'+
 '<div class="sheet"><label class="pref"><span>Name</span><input id="dsName" class="field wide" maxlength="80" value="'+esc(d.name)+'"></label>'+
 '<div class="pref vertical"><span>Labels<small>Categories for your examples, such as positive, negative, spam. Optional.</small></span><div class="chips ds-labels">'+d.labels.map((l,i)=>'<span class="chip">'+esc(l)+'<button class="icon" data-action="dsLabelDrop" data-n="'+i+'" title="Remove label">'+icon('x')+'</button></span>').join('')+'<input id="dsLabelNew" class="field" maxlength="40" placeholder="Add a label and press Enter"></div></div>'+
 '<label class="pref vertical">Instructions for the model<small>Optional system prompt saved with every example.</small><textarea id="dsSystem" rows="2" maxlength="4000" placeholder="You are a helpful assistant. Answer briefly.">'+esc(d.system||'')+'</textarea></label>'+
 '<label class="pref"><span>Use in chats<small>Instant teaching: every chat shows the model the examples closest to your message. No training needed.</small></span><input role="switch" type="checkbox" id="dsTeach" '+(settings.teach===train.id?'checked':'')+'></label></div>'+
 '<div class="subline"><span>'+d.rows.length.toLocaleString()+' examples · '+d.rows.filter(r=>r.label).length+' labelled</span><span class="row-btns">'+
  '<button class="select-btn" data-action="dsFilter"><span>'+esc(filterName)+'</span>'+icon('down')+'</button>'+
  (L?'<button class="soft" data-action="labelStop">'+icon('x')+' Stop · '+L.done+'/'+L.total+'</button>':
   '<button class="soft" data-action="labelAuto" title="Let the selected model pick a label for each unlabelled example">'+icon('spark')+' Auto-label</button><button class="soft" data-action="labelAnswers" title="Let the selected model write missing answers">'+icon('pen')+' Write answers</button>')+
  '<button class="soft" data-action="dsExport">'+icon('export')+' Export</button><button class="primary" data-action="dsAdd">'+icon('plus')+' Add example</button></span></div>'+
 (L?'<progress value="'+L.done+'" max="'+L.total+'"></progress>':'')+
 '<div class="sheet ds-table"><div class="ds-row ds-head"><span>#</span><span>Prompt</span><span>Answer</span><span>Label</span><span></span></div>'+
 (slice.length?slice.map(([r,i])=>'<div class="ds-row" data-row="'+i+'"><span class="ds-n">'+(i+1)+'</span><textarea data-field="prompt" data-n="'+i+'" rows="2" placeholder="What the user says">'+esc(r.prompt)+'</textarea><textarea data-field="response" data-n="'+i+'" rows="2" placeholder="The answer you want">'+esc(r.response)+'</textarea><button class="select-btn ds-label'+(r.label?' set':'')+'" data-action="dsRowLabel" data-n="'+i+'"><span>'+esc(r.label||'None')+'</span>'+icon('down')+'</button><button class="icon" title="Delete example" data-action="dsRowDrop" data-n="'+i+'">'+icon('x')+'</button></div>').join(''):
  '<div class="pref"><span>No examples here yet<small>Add one, import a file, or change the filter.</small></span></div>')+'</div>'+
 (pages>1?'<div class="subline"><span>Page '+(train.page+1)+' of '+pages+'</span><span class="row-btns"><button class="soft" data-action="dsPage" data-n="-1"'+(train.page?'':' disabled')+'>Previous</button><button class="soft" data-action="dsPage" data-n="1"'+(train.page<pages-1?'':' disabled')+'>Next</button></span></div>':'')+
 '<div class="subline"><span>Ready to change the model itself?</span><button class="soft" data-action="dsTrain">'+icon('cap')+' Fine-tune with this dataset</button></div>';
}
const bitsOf=m=>{const q=quantOf(m);return /^F32/.test(q)?32:/^(F16|BF16)/.test(q)?16:/^Q8/.test(q)?8.5:/^Q6/.test(q)?6.6:/^Q5/.test(q)?5.7:/^(Q3|IQ3)/.test(q)?3.9:/^(Q2|IQ2|IQ1)/.test(q)?3:4.85};
function trainEstimate(m,chars,epochs){
 const params=m.size*8/bitsOf(m),f32=params*4,ram=params*16+1.5e9;
 const tokens=Math.max(chars/3.5,1),secs=tokens*epochs*(params/5e8)/9;
 return {params,f32,ram,secs};
}
const fmtTime=s=>s<90?'about a minute':s<3600?'about '+Math.round(s/60)+' minutes':'about '+(s/3600).toFixed(s<36000?1:0)+' hours';
function fineTunePanel(){
 const j=train.job,list=models.filter(usable).sort((a,b)=>a.size-b.size);
 if(!list.some(m=>m.path===j.model))j.model=(list.find(m=>m.size<1.3e9)||list[0])?.path||'';
 if(!train.list.some(d=>d.id===j.dataset))j.dataset=train.list[0]?.id||'';
 const m=list.find(x=>x.path===j.model),ds=train.list.find(d=>d.id===j.dataset);
 if(!j.name&&m)j.name=m.name.replace(QUANT,'')+'-'+(ds?.name||'tuned').replace(/[^\w-]+/g,'-').toLowerCase();
 const r=train.run,done=train.done;
 let est='';
 if(m&&ds){
  const chars=ds.chars||ds.rows*300,e=trainEstimate(m,chars,j.epochs);
  const ramOk=e.ram<available*1.05,big=e.params>2e9;
  est='<div class="pref'+(ramOk&&!big?'':' warn')+'"><i class="tile">'+icon(ramOk&&!big?'info':'alert')+'</i><span>Estimate for this PC<small>'+
   (e.params/1e9).toFixed(1)+'B parameters · needs about '+fmtSize(e.ram)+' of RAM ('+fmtSize(available)+' free) and '+fmtSize(e.f32*2)+' of free disk while training · '+fmtTime(e.secs)+'. The result is saved as an 8-bit model ('+fmtSize(e.params*1.07)+').'+
   (big?' Models above 2B take many hours on a laptop; 0.5B to 1.5B models are the practical choice.':'')+(ramOk?'':' Not enough free RAM. Close other apps or choose a smaller model.')+'</small></span></div>';
 }
 const progress=r?'<div class="sheet train-run"><div class="pref"><i class="spinner"></i><span>'+esc({prepare:'Preparing',convert:'Expanding the model to full precision',train:'Training',save:'Saving the new model'}[r.phase]||'Working')+
  (r.phase==='train'&&r.steps?' · epoch '+(r.epoch+1)+' of '+j.epochs+' · '+r.step+'/'+r.steps:'')+'<small>'+
  (r.loss!=null?'Loss '+r.loss.toFixed(3)+(r.acc!=null?' · token accuracy '+r.acc.toFixed(1)+'%':'')+(r.eta?' · this epoch ends in '+esc(r.eta):''):r.phase==='convert'?'This takes a minute and needs free disk space.':'Keep Mote open. You can keep using other apps.')+
  '</small></span><button class="soft" data-action="trainStop">'+icon('x')+' Stop</button></div>'+(r.phase==='train'&&r.steps?'<progress value="'+((r.epoch||0)*r.steps+r.step)+'" max="'+(j.epochs*r.steps)+'"></progress>':'<progress></progress>')+'</div>':'';
 const result=done?'<div class="sheet"><div class="pref'+(done.error?' warn':'')+'"><i class="tile">'+icon(done.error?'alert':'check')+'</i><span>'+(done.error?esc(done.error):'Training finished')+'<small>'+(done.error?esc(done.detail||''):esc(done.path))+'</small></span>'+(done.path?'<button class="primary" data-action="trainUse">'+icon('chat')+' Chat with it</button>':'')+'</div></div>':'';
 const opt=(key,label,help,values,fmt)=>'<div class="pref"><span>'+label+'<small>'+help+'</small></span><button class="select-btn" data-action="trainOpt" data-key="'+key+'"><span>'+esc(fmt(j[key]))+'</span>'+icon('down')+'</button></div>';
 trainOptValues={epochs:[1,2,3,5,8,12].map(n=>[n,n+(n===1?' pass':' passes')]),lr:[[1e-5,'Gentle · 1e-5'],[3e-5,'Light · 3e-5'],[1e-4,'Standard · 1e-4'],[3e-4,'Strong · 3e-4']],context:[[256,'256 tokens'],[512,'512 tokens'],[1024,'1,024 tokens'],[2048,'2,048 tokens']]};
 const lab=(k,v)=>(trainOptValues[k].find(x=>x[0]===v)||[,String(v)])[1];
 return '<div class="sheet"><div class="pref warn"><i class="tile">'+icon('cap')+'</i><span>Fine-tuning changes the model itself<small>Mote expands the model to full precision, trains it on your examples with llama.cpp on the CPU, and saves a new 8-bit model in your library. The original model is not changed. On a laptop this is slow: start with a 0.5B to 1.5B model and a few hundred examples. For quick results use “Use in chats” on a dataset instead.</small></span></div></div>'+
 progress+result+
 '<div class="sheet"><div class="pref"><span>Model to train<small>'+(m?fmtSize(m.size)+' · '+esc(m.name):'Open a GGUF model first')+'</small></span><button class="select-btn" data-action="trainModel"'+(r?' disabled':'')+'><span>'+esc(m?pretty(m):'Select model')+'</span>'+icon('down')+'</button></div>'+
 '<div class="pref"><span>Dataset<small>'+(ds?ds.rows+' examples. Only examples with an answer are used.':'Create a dataset in the Datasets tab')+'</small></span><button class="select-btn" data-action="trainData"'+(r?' disabled':'')+'><span>'+esc(ds?.name||'Select dataset')+'</span>'+icon('down')+'</button></div>'+
 opt('epochs','Passes over the data','More passes learn more, but can over-fit small datasets.',0,v=>lab('epochs',v))+
 opt('lr','Learning rate','How strongly each step changes the model.',0,v=>lab('lr',v))+
 opt('context','Training window','Longer windows fit longer examples but need more memory.',0,v=>lab('context',v))+
 '<label class="pref"><span>New model name</span><input id="trainName" class="field wide" maxlength="80" value="'+esc(j.name)+'"></label>'+est+
 '<div class="studio-go"><button class="primary big'+(r?' working':'')+'" data-action="trainGo"'+(r||!m||!ds?' disabled':'')+'>'+(r?'<i class="spinner"></i> Training…':icon('cap')+' Start fine-tuning')+'</button></div></div>';
}
let trainOptValues={};
function bindTraining(){
 const on=(id,ev,fn)=>{const el=$('#'+id);if(el)el[ev]=e=>fn(el,e)};
 on('dsName','oninput',el=>{train.ds.name=el.value;dsSaveSoon()});
 on('dsSystem','oninput',el=>{train.ds.system=el.value;dsSaveSoon()});
 on('dsTeach','onchange',el=>{settings.teach=el.checked?train.id:'';train.teach=el.checked?train.ds:null;save();toast(el.checked?'Chats now learn from “'+train.ds.name+'”':'Instant teaching off')});
 on('dsLabelNew','onkeydown',(el,e)=>{if(e.key!=='Enter')return;const v=el.value.trim();if(v&&!train.ds.labels.includes(v)){train.ds.labels.push(v);dsSaveSoon();paintTraining();$('#dsLabelNew')?.focus()}});
 on('trainName','oninput',el=>train.job.name=el.value);
 $$('.ds-row textarea').forEach(t=>t.oninput=()=>{train.ds.rows[+t.dataset.n][t.dataset.field]=t.value;dsSaveSoon()});
}
// Import: JSONL, JSON, CSV/TSV or plain text, in the common dataset shapes.
function parseCsv(text,sep){
 const rows=[];let row=[],cell='',q=false;
 for(let i=0;i<text.length;i++){
  const c=text[i];
  if(q){if(c==='"'){if(text[i+1]==='"'){cell+='"';i++}else q=false}else cell+=c}
  else if(c==='"')q=true;else if(c===sep){row.push(cell);cell=''}
  else if(c==='\n'||c==='\r'){if(c==='\r'&&text[i+1]==='\n')i++;row.push(cell);cell='';if(row.some(x=>x.trim()))rows.push(row);row=[]}
  else cell+=c;
 }
 row.push(cell);if(row.some(x=>x.trim()))rows.push(row);
 return rows;
}
function rowFrom(o){
 if(typeof o==='string')return {prompt:o,response:'',label:''};
 if(!o||typeof o!=='object')return null;
 const label=String(o.label??o.category??o.class??o.tag??'');
 const msgs=o.messages||o.conversations;
 if(Array.isArray(msgs)){
  const role=m=>(m.role||m.from||'').toLowerCase(),text=m=>String(m.content??m.value??'');
  const sys=msgs.find(m=>role(m)==='system'),u=msgs.find(m=>['user','human'].includes(role(m))),a=msgs.find(m=>['assistant','gpt','model','bot'].includes(role(m)));
  return u?{prompt:text(u),response:a?text(a):'',label,system:sys?text(sys):undefined}:null;
 }
 const p=o.prompt??o.question??o.instruction??o.input??o.query??o.text??o.sentence??o.content;
 const r=o.response??o.answer??o.output??o.completion??o.chosen??'';
 if(p==null)return null;
 const extra=o.instruction!=null&&o.input?'\n\n'+o.input:'';
 return {prompt:String(p)+extra,response:String(o.instruction!=null&&o.output!=null?o.output:r),label};
}
function parseDataset(text,ext){
 text=text.replace(/^\uFEFF/,'');
 let out=[];
 if(ext==='jsonl'||(ext!=='json'&&/^\s*\{/.test(text)&&text.trim().split('\n').length>1&&!/^\s*\[/.test(text))){
  for(const line of text.split('\n')){if(!line.trim())continue;try{const r=rowFrom(JSON.parse(line));if(r)out.push(r)}catch{}}
 }else if(ext==='json'||/^\s*[\[{]/.test(text)){
  try{let v=JSON.parse(text);if(!Array.isArray(v))v=v.rows||v.data||v.examples||[];out=v.map(rowFrom).filter(Boolean)}catch{}
 }else if(ext==='csv'||ext==='tsv'){
  const rows=parseCsv(text,ext==='tsv'?'\t':(text.split('\n')[0].split('\t').length>text.split('\n')[0].split(',').length?'\t':','));
  const head=rows[0]?.map(h=>h.trim().toLowerCase())||[];
  const find=names=>head.findIndex(h=>names.includes(h));
  let p=find(['prompt','question','input','instruction','text','query','sentence']),r=find(['response','answer','output','completion','reply']),l=find(['label','category','class','tag']);
  const hasHead=p>=0||r>=0||l>=0;if(!hasHead){p=0;r=rows[0]?.length>1?1:-1;l=rows[0]?.length>2?2:-1}
  out=rows.slice(hasHead?1:0).map(c=>({prompt:c[p]??'',response:r>=0?c[r]??'':'',label:l>=0?(c[l]??'').trim():''}));
 }else{
  out=text.split(/\n\s*\n/).map(b=>b.trim()).filter(Boolean).map(b=>({prompt:b,response:'',label:''}));
 }
 return out.filter(r=>r.prompt.trim()||r.response.trim()).map(r=>({prompt:r.prompt,response:r.response,label:r.label||'',...(r.system?{system:r.system}:{})}));
}
function openDataset(id,data){
 train.id=id;train.ds=data;train.page=0;train.filter='all';train.tab='Datasets';
 data.labels=data.labels||[];data.rows=data.rows||[];
 for(const r of data.rows)if(r.label&&!data.labels.includes(r.label))data.labels.push(r.label);
 paintTraining();
}
function dsCreate(data){
 const id=dsId();data.updated=Date.now();send('dsSave',{id,data});
 train.list.unshift({id,name:data.name,rows:data.rows.length,labelled:data.rows.filter(r=>r.label).length,labels:data.labels,updated:data.updated});
 openDataset(id,data);
}
function dsExport(format){
 const d=train.ds,name=d.name||'dataset';
 let text='';
 if(format==='csv'){
  const q=s=>'"'+String(s??'').replaceAll('"','""')+'"';
  text='prompt,response,label\n'+d.rows.map(r=>[r.prompt,r.response,r.label].map(q).join(',')).join('\n')+'\n';
 }else text=d.rows.map(r=>JSON.stringify({messages:[...((r.system||d.system)?[{role:'system',content:r.system||d.system}]:[]),{role:'user',content:r.prompt},{role:'assistant',content:r.response}],...(r.label?{label:r.label}:{})})).join('\n')+'\n';
 send('export',{name,ext:format,text});
}
// Model-assisted labelling and answer drafting, one example at a time with the selected chat model.
const LABEL_ID=1e9;
function labelStart(kind){
 if(!pick())return toast('Select a local model first.');
 if(busy)return toast('Wait for the chat reply to finish.');
 const d=train.ds;
 if(kind==='label'&&!d.labels.length)return toast('Add at least two labels first.');
 const todo=visibleRows().filter(([r])=>kind==='label'?!r.label&&(r.prompt.trim()||r.response.trim()):!r.response.trim()&&r.prompt.trim()).map(([,i])=>i);
 if(!todo.length)return toast(kind==='label'?'Every example here already has a label.':'Every example here already has an answer.');
 train.label={kind,todo,done:0,total:todo.length,id:LABEL_ID,text:'',stop:false};
 paintTraining();labelNext();
}
function labelNext(){
 const L=train.label;if(!L)return;
 if(L.stop||L.done>=L.total){train.label=null;dsSaveSoon();if(page==='training')paintTraining();return toast(L.stop?'Stopped':'Done · '+L.done+' examples');}
 const d=train.ds,r=d.rows[L.todo[L.done]];
 const messages=L.kind==='label'?
  [{role:'system',content:'You classify examples. Reply with exactly one label from this list and nothing else: '+d.labels.join(', ')+'.'},
   {role:'user',content:'Example:\n'+r.prompt+(r.response?'\n\nAnswer:\n'+r.response:'')+'\n\nLabel:'}]:
  [{role:'system',content:(r.system||d.system||settings.system)},{role:'user',content:r.prompt}];
 L.id++;L.text='';
 send('chat',{id:L.id,request:{config:engineConfig(),messages,temperature:L.kind==='label'?0:.6,limit:L.kind==='label'?16:1024,top_p:.95,min_p:.05,repeat_penalty:1.05}});
}
function labelResult(){
 const L=train.label,d=train.ds,r=d.rows[L.todo[L.done]];
 const out=L.text.replace(/<think>[\s\S]*?<\/think>/g,'').trim();
 if(L.kind==='label'){
  const low=out.toLowerCase();
  const hit=d.labels.map(l=>[l,low.indexOf(l.toLowerCase())]).filter(([,i])=>i>=0).sort((a,b)=>a[1]-b[1])[0];
  if(hit)r.label=hit[0];
 }else if(out)r.response=out;
 L.done++;dsSaveSoon();
 if(page==='training'&&train.ds)paintTraining();
 labelNext();
}
// Instant teaching: pick the dataset examples closest to the message and show them to the model.
function teachExamples(text){
 const d=train.teach;if(!d?.rows?.length||!text)return '';
 const words=s=>new Set(String(s).toLowerCase().match(/[\p{L}\p{N}]{3,}/gu)||[]);
 const q=words(text);if(!q.size)return '';
 const scored=d.rows.filter(r=>r.prompt&&r.response).map(r=>{const w=words(r.prompt);let n=0;for(const x of w)if(q.has(x))n++;return [n/Math.sqrt(w.size+1),r]}).filter(([s])=>s>0).sort((a,b)=>b[0]-a[0]).slice(0,4);
 if(!scored.length)return '';
 return '\n\nThe user taught you with these examples. When a question matches one, answer the same way and keep its facts:\n\n'+scored.map(([,r])=>'User: '+r.prompt.trim()+'\nAssistant: '+r.response.trim()).join('\n\n')+(d.system?'\n\n'+d.system:'');
}
function trainEvent(e){
 switch(e.type){
 case 'datasets':
  train.list=e.items||[];
  if(train.pendingOpen){const id=train.pendingOpen;train.pendingOpen='';send('dsLoad',{id})}
  if(page==='training')paintTraining();return true;
 case 'dataset':
  if(e.id===settings.teach&&e.data)train.teach=e.data;
  if(trainDatasetHook(e))return true;
  if(train.wantOpen===e.id&&e.data){train.wantOpen='';openDataset(e.id,e.data)}
  return true;
 case 'dsFile':{
  const rows=parseDataset(e.text||'',e.ext||'');
  if(!rows.length)return toast('No examples found. Use CSV with prompt and response columns, or JSONL.'),true;
  dsCreate({...dsNew(e.name||'Imported'),rows});toast(rows.length.toLocaleString()+' examples imported');return true;
 }
 case 'trainProgress':
  train.run={...train.run,...e};
  if(page==='training'&&train.tab==='Fine-tune'){
   const p=panel.querySelector('.train-run');if(p&&train.run.phase===e.phase&&e.step!=null)paintTraining();else if(!p||e.text)paintTraining();
  }return true;
 case 'trainDone':
  train.run=null;train.done=e.cancelled?null:e;
  if(e.path)toast('Your trained model is ready');else if(!e.cancelled)toast(e.error||'Training failed');
  if(page==='training')paintTraining();return true;
 }
 const L=train.label;
 if(L&&e.id===L.id){
  if(e.type==='token')L.text+=e.text;
  else if(e.type==='done')labelResult();
  else if(e.type==='error'){train.label=null;toast(e.error);if(page==='training')paintTraining()}
  else if(e.type==='ready'){loaded=true;chromeUI()}
  return true;
 }
 return false;
}
Object.assign(actions,{
 training:openTraining,
 trainTab:n=>{train.tab=trainTabs[n];if(train.tab==='Fine-tune'&&!train.done&&!train.run)train.done=null;paintTraining()},
 dsCreate:()=>dsCreate(dsNew()),
 dsImport:()=>send('dsImport'),
 dsFromChats:()=>{
  const rows=[];
  for(const c of chats){const m=c.messages||[];for(let i=0;i<m.length-1;i++)if(m[i].role==='user'&&!m[i].auto&&m[i].content&&m[i+1].role==='assistant'&&m[i+1].content)rows.push({prompt:m[i].content,response:m[i+1].content,label:''})}
  if(!rows.length)return toast('No saved chats with replies yet.');
  dsCreate({...dsNew('From my chats'),rows});toast(rows.length+' examples from your chats');
 },
 dsOpen:(_,el)=>{train.wantOpen=el.dataset.key;send('dsLoad',{id:el.dataset.key})},
 dsClose:()=>{dsFlush();train.ds=null;train.id='';send('dsList');paintTraining()},
 dsDelete:(_,el)=>{const d=train.list.find(x=>x.id===el.dataset.key);train.delId=el.dataset.key;modal('Delete dataset?','<p>This permanently removes “'+esc(d?.name||'')+'” and its '+(d?.rows||0)+' examples from this PC.</p>'+buttons('dsDeleteYes','Delete'))},
 dsDeleteYes:()=>{dismiss();if(settings.teach===train.delId){settings.teach='';train.teach=null;save()}send('dsRemove',{id:train.delId})},
 dsAdd:()=>{train.ds.rows.unshift({prompt:'',response:'',label:''});train.filter='all';train.page=0;dsSaveSoon();paintTraining();panel.querySelector('.ds-row:not(.ds-head) textarea')?.focus()},
 dsRowDrop:n=>{train.ds.rows.splice(n,1);dsSaveSoon();paintTraining()},
 dsRowLabel:(n,el)=>openMenu(el,[{value:'',label:'None',selected:!train.ds.rows[n].label},...train.ds.labels.map(l=>({value:l,label:l,selected:train.ds.rows[n].label===l}))],it=>{train.ds.rows[n].label=it.value;dsSaveSoon();paintTraining()},{width:200}),
 dsLabelDrop:n=>{const l=train.ds.labels.splice(n,1)[0];for(const r of train.ds.rows)if(r.label===l)r.label='';dsSaveSoon();paintTraining()},
 dsFilter:(_,el)=>openMenu(el,[{value:'all',label:'All examples'},{value:'unlabelled',label:'Unlabelled'},{value:'noanswer',label:'No answer yet'},...(train.ds.labels.length?[{section:'Labels'}]:[]),...train.ds.labels.map(l=>({value:l,label:l}))].map(x=>({...x,selected:x.value===train.filter})),it=>{train.filter=it.value;train.page=0;paintTraining()},{width:220}),
 dsPage:n=>{train.page+=n;paintTraining();panel.scrollTop=0},
 dsExport:(_,el)=>openMenu(el,[{value:'jsonl',label:'JSONL',sub:'Chat format for training tools',icon:'code'},{value:'csv',label:'CSV',sub:'prompt, response, label · opens in Excel',icon:'file'}],it=>dsExport(it.value),{width:260}),
 dsTrain:()=>{train.job.dataset=train.id;train.job.name='';train.tab='Fine-tune';dsFlush();send('dsList');paintTraining()},
 labelAuto:()=>labelStart('label'),labelAnswers:()=>labelStart('answer'),
 labelStop:()=>{if(train.label)train.label.stop=true;toast('Stopping after this example')},
 trainModel:(_,el)=>openMenu(el,models.filter(usable).sort((a,b)=>a.size-b.size).map(m=>({value:m.path,label:pretty(m),icon:'box',selected:m.path===train.job.model,badges:m.size<1.3e9?[['Good size','live']]:m.size>3e9?[['Very slow','raw']]:[],sub:fmtSize(m.size)+' · '+quantOf(m)})),it=>{train.job.model=it.value;train.job.name='';paintTraining()},{width:380,search:'Search models'}),
 trainData:(_,el)=>openMenu(el,train.list.map(d=>({value:d.id,label:d.name,sub:d.rows+' examples',icon:'book',selected:d.id===train.job.dataset})),it=>{train.job.dataset=it.value;train.job.name='';paintTraining()},{width:300}),
 trainOpt:(_,el)=>{const k=el.dataset.key;openMenu(el,trainOptValues[k].map(([v,l])=>({value:v,label:l,selected:v===train.job[k]})),it=>{train.job[k]=it.value;paintTraining()},{width:220})},
 trainGo:()=>{
  const j=train.job;if(train.run)return;
  if(busy||train.label)return toast('Wait for the model to finish first.');
  train.done=null;train.run={phase:'prepare'};paintTraining();
  // Free the chat model's memory; training needs all of it.
  release();
  train.wantTrain=j.dataset;train.wantOpen='';send('dsLoad',{id:j.dataset});
 },
 trainStop:()=>{send('trainCancel');toast('Stopping training…')},
 trainUse:()=>{const p=train.done?.path;if(!p)return;send('refresh');train.useAfter=p;setTimeout(()=>{if(models.some(m=>m.path===p)){choose(p);backChat();toast(pretty(models.find(m=>m.path===p))+' selected')}},600)}
});
// The dataset is loaded fresh before training so unsaved edits are included.
const trainDatasetHook=e=>{
 if(e.type!=='dataset'||train.wantTrain!==e.id)return false;
 train.wantTrain='';
 const d=e.data||{rows:[]},j=train.job;
 const rows=d.rows.filter(r=>r.prompt?.trim()&&r.response?.trim()).map(r=>[r.system||d.system||'',r.prompt,r.response]);
 if(!rows.length){train.run=null;train.done={error:'This dataset has no examples with both a prompt and an answer.'};paintTraining();return true}
 send('train',{model:j.model,rows,epochs:j.epochs,lr:j.lr,context:j.context,name:j.name||'trained'});
 return true;
};
