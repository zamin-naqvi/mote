// Vision: image and video datasets, box labelling, YOLO auto-label, training and export. All on this PC.
const vis={ready:false,busy:false,sets:[],models:[],id:'',set:null,view:'list',cur:0,sel:-1,cls:0,filter:'all',
 setup:null,predict:null,imports:null,run:null,done:null,exporting:'',job:{base:'yolov8n',epochs:30,imgsz:640,name:''},
 fps:1,img:{},saveTimer:0,drag:null,statusAsked:false};
const VIS_MAX=1280,VIS_THUMB=220;
const visClassColor=i=>['#e11d48','#2563eb','#16a34a','#d97706','#7c3aed','#0891b2','#db2777','#65a30d','#ea580c','#4f46e5'][i%10];
const visLabelled=im=>im.boxes.length>0||im.empty;
function visSaveSoon(){
 clearTimeout(vis.saveTimer);
 vis.saveTimer=setTimeout(visFlush,400);
}
function visFlush(){
 clearTimeout(vis.saveTimer);
 if(!vis.set)return;
 vis.set.updated=Date.now();
 const {thumbs,...meta}=vis.set;
 send('vSave',{id:vis.id,data:meta});
}
function visionPanel(){
 if(!vis.statusAsked){vis.statusAsked=true;send('vStatus')}
 if(vis.view==='label'&&vis.set)return visLabeller();
 if(vis.view==='set'&&vis.set)return visSetView();
 return visListView();
}
function visSetupCard(){
 const s=vis.setup;
 if(vis.ready)return '<div class="pref"><i class="tile">'+icon('check')+'</i><span>YOLO is ready<small>Auto-labelling, training and export run on this PC, offline. YOLO by Ultralytics, AGPL-3.0.</small></span></div>';
 if(s?.running)return '<div class="pref"><i class="spinner"></i><span>Setting up YOLO<small>'+esc(s.text||'Starting')+'</small></span></div><progress></progress>';
 return '<div class="pref warn"><i class="tile">'+icon('download')+'</i><span>One-time setup for auto-label and training<small>Labelling works now. Auto-labelling, training and export need Python, PyTorch for the CPU and Ultralytics YOLO (AGPL-3.0): about 1 GB, downloaded once into Mote’s data folder. After that everything works offline.'+(s?.error?'<br><b>Last try failed:</b> '+esc(s.error):'')+'</small></span><button class="primary" data-action="visSetup">'+icon('download')+' Set up</button></div>';
}
function visListView(){
 const cards=vis.sets.map(d=>'<div class="pack vis-card"><button class="vis-cover" data-action="visOpen" data-key="'+esc(d.id)+'">'+(d.cover?'<img src="'+d.cover+'" alt="">':icon('image'))+'</button><div class="pack-top"><b>'+esc(d.name||'Untitled')+'</b></div><p>'+d.images+' images · '+d.labelled+' labelled'+(d.classes?.length?' · '+esc(d.classes.join(', ')):'')+'</p><div class="pack-foot"><span>'+(d.updated?new Date(d.updated).toLocaleDateString():'')+'</span><span><button class="icon" title="Delete dataset" data-action="visDelete" data-key="'+esc(d.id)+'">'+icon('x')+'</button><button class="soft" data-action="visOpen" data-key="'+esc(d.id)+'">Open</button></span></div></div>').join('');
 const models=vis.models.map(m=>'<div class="pref"><i class="tile">'+icon('eye')+'</i><span>'+esc(m.name)+'<small>'+esc((m.classes||[]).join(', '))+(m.map50!=null?' · mAP50 '+(m.map50*100).toFixed(1)+'%':'')+' · '+fmtSize(m.size)+(m.epochs?' · '+m.epochs+' epochs':'')+'</small></span>'+
  (vis.exporting===m.name?'<span class="row-btns"><i class="spinner"></i> Exporting…</span>':'<span class="row-btns"><button class="soft" data-action="visExport" data-key="'+esc(m.name)+'">'+icon('export')+' Export</button><button class="icon" title="Delete model" data-action="visModelDelete" data-key="'+esc(m.name)+'">'+icon('x')+'</button></span>')+'</div>').join('');
 return '<div class="sheet">'+visSetupCard()+'</div>'+
  '<div class="subline"><span>Image datasets</span><button class="primary" data-action="visCreate">'+icon('plus')+' New dataset</button></div>'+
  (cards?'<div class="packs">'+cards+'</div>':'<div class="sheet"><div class="pref"><i class="tile">'+icon('image')+'</i><span>No image datasets yet<small>Create one, add photos or videos, then draw boxes around the things you want the model to find. Videos are split into frames.</small></span></div></div>')+
  '<div class="subline"><span>Your YOLO models</span></div><div class="sheet">'+(models||'<div class="pref"><span>No trained models yet<small>Train one from a labelled dataset. Export it as PyTorch, ONNX or TorchScript.</small></span></div>')+'</div>';
}
function visRows(){
 const s=vis.set;return s.images.map((im,i)=>[im,i]).filter(([im])=>vis.filter==='all'||(vis.filter==='unlabelled'?!visLabelled(im):vis.filter==='labelled'?visLabelled(im):vis.filter==='auto'?im.auto:im.boxes.some(b=>s.classes[b[0]]===vis.filter)));
}
function visSetView(){
 const s=vis.set,rows=visRows(),labelled=s.images.filter(visLabelled).length;
 const I=vis.imports,P=vis.predict,R=vis.run,D=vis.done;
 const per={};for(const im of s.images)for(const b of im.boxes)per[b[0]]=(per[b[0]]||0)+1;
 const filterName={all:'All images',unlabelled:'Unlabelled',labelled:'Labelled',auto:'Auto-labelled, check them'}[vis.filter]||'Class: '+vis.filter;
 const j=vis.job;
 if(!j.name)j.name=(s.name||'yolo').toLowerCase().replace(/[^\w-]+/g,'-')+'-yolov8n';
 const secs=Math.max(30,labelled*j.epochs*0.55*(j.imgsz/640)**2),bases=[['yolov8n','YOLOv8n · pretrained'],...vis.models.map(m=>[m.name,m.name+' · continue training'])];
 const train=!vis.ready?'':'<div class="sheet"><div class="pref"><i class="tile">'+icon('cap')+'</i><span>Train a YOLO model<small>Starts from YOLOv8n and learns your classes. Runs on the CPU: '+labelled+' labelled images × '+j.epochs+' epochs takes '+fmtTime(secs)+'. Aim for 20+ boxes per class.</small></span></div>'+
  (R?'<div class="pref"><i class="spinner"></i><span>'+(R.epoch?'Epoch '+R.epoch+' of '+R.epochs+(R.batch?' · batch '+R.batch+'/'+R.batches:''):'Preparing the dataset')+'<small>'+(R.loss!=null?'Loss '+R.loss.toFixed(3):'')+(R.map50!=null?' · mAP50 '+(R.map50*100).toFixed(1)+'%':'')+'</small></span><button class="soft" data-action="visStop">'+icon('x')+' Stop</button></div><progress value="'+(R.epoch?(R.epoch-1+(R.batch||0)/(R.batches||1)):0)+'" max="'+(R.epochs||j.epochs)+'"></progress>':
  '<div class="pref"><span>Start from</span><button class="select-btn" data-action="visOpt" data-key="base"><span>'+esc((bases.find(b=>b[0]===j.base)||bases[0])[1])+'</span>'+icon('down')+'</button></div>'+
  '<div class="pref"><span>Epochs<small>Passes over your images. More epochs learn more.</small></span><button class="select-btn" data-action="visOpt" data-key="epochs"><span>'+j.epochs+' epochs</span>'+icon('down')+'</button></div>'+
  '<div class="pref"><span>Image size<small>Smaller trains faster; larger finds small objects.</small></span><button class="select-btn" data-action="visOpt" data-key="imgsz"><span>'+j.imgsz+' px</span>'+icon('down')+'</button></div>'+
  '<label class="pref"><span>Model name</span><input id="visName" class="field wide" maxlength="60" value="'+esc(j.name)+'"></label>'+
  '<div class="studio-go"><button class="primary big" data-action="visTrain"'+(labelled<2||!s.classes.length?' disabled title="Label at least 2 images"':'')+'>'+icon('cap')+' Start training</button></div>')+
  (D?'<div class="pref'+(D.error?' warn':'')+'"><i class="tile">'+icon(D.error?'alert':'check')+'</i><span>'+(D.error?esc(D.error):'Model trained: '+esc(D.name))+'<small>'+(D.error?'':(D.map50!=null?'mAP50 '+(D.map50*100).toFixed(1)+'% on validation images. ':'')+'Use it to auto-label more images, or export it.')+'</small></span>'+(D.error?'':'<button class="soft" data-action="visExport" data-key="'+esc(D.name)+'">'+icon('export')+' Export</button>')+'</div>':'')+'</div>';
 return '<button class="return" data-action="visBack">'+icon('back')+' All image datasets</button>'+
 '<div class="sheet"><label class="pref"><span>Name</span><input id="visSetName" class="field wide" maxlength="80" value="'+esc(s.name)+'"></label>'+
 '<div class="pref vertical"><span>Classes<small>What the model should find, such as car, person or logo. Press 1-9 while labelling to pick one.</small></span><div class="chips ds-labels">'+s.classes.map((c,i)=>'<span class="chip"><i class="vis-dot" style="background:'+visClassColor(i)+'"></i>'+esc(c)+' <small>'+(per[i]||0)+'</small><button class="icon" data-action="visClassDrop" data-n="'+i+'" title="Remove class">'+icon('x')+'</button></span>').join('')+'<input id="visClassNew" class="field" maxlength="40" placeholder="Add a class and press Enter"></div></div></div>'+
 '<div class="subline"><span>'+s.images.length+' images · '+labelled+' labelled</span><span class="row-btns">'+
  '<button class="select-btn" data-action="visFilter"><span>'+esc(filterName)+'</span>'+icon('down')+'</button>'+
  '<button class="select-btn" data-action="visFps" title="How many frames to take from videos"><span>Video: '+({2:'2 frames/s',1:'1 frame/s',0.5:'1 frame/2 s',0.2:'1 frame/5 s'}[vis.fps])+'</span>'+icon('down')+'</button>'+
  (P?'<button class="soft" data-action="visStop">'+icon('x')+' Stop · '+P.done+'/'+P.total+'</button>':'<button class="soft" data-action="visAuto"'+(vis.ready?'':' disabled title="Set up YOLO first"')+'>'+icon('spark')+' Auto-label</button>')+
  '<button class="primary" data-action="visAdd"'+(I?' disabled':'')+'>'+icon('plus')+' Add photos or videos</button></span></div>'+
 (I?'<div class="sheet"><div class="pref"><i class="spinner"></i><span>Adding '+esc(I.name||'')+'<small>'+I.done+' images added'+(I.frames?' · reading video frames':'')+'</small></span></div></div>':'')+
 (P?'<progress value="'+P.done+'" max="'+P.total+'"></progress>':'')+
 (rows.length?'<div class="vis-grid">'+rows.map(([im,i])=>'<button class="vis-tile'+(visLabelled(im)?' done':'')+(im.auto?' auto':'')+'" data-action="visLabel" data-n="'+i+'">'+(s.thumbs[i]?'<img src="'+s.thumbs[i]+'" alt="">':'')+'<span>'+(im.empty?'None':im.boxes.length?im.boxes.length+' box'+(im.boxes.length>1?'es':''):'To label')+'</span></button>').join('')+'</div>':
  '<div class="sheet"><div class="pref"><span>'+(s.images.length?'No images match this filter':'No images yet')+'<small>Add photos (JPG, PNG, WebP) or videos (MP4, WebM). You can also drop them on the button.</small></span></div></div>')+
 '<div class="sheet">'+visSetupCard()+'</div>'+train;
}
function visLabeller(){
 const s=vis.set,im=s.images[vis.cur];
 if(!im){vis.view='set';return visSetView()}
 const data=vis.img[im.file];
 if(!data)send('vImage',{id:vis.id,file:im.file});
 return '<div class="vis-bar"><button class="return" data-action="visGrid">'+icon('back')+' All images</button><span class="vis-count">'+(vis.cur+1)+' / '+s.images.length+'</span>'+
  '<button class="icon" data-action="visPrev" title="Previous (←)">'+icon('back')+'</button><button class="icon vis-next" data-action="visNext" title="Next (→)">'+icon('back')+'</button></div>'+
  '<div class="vis-classes">'+(s.classes.length?s.classes.map((c,i)=>'<button class="'+(i===vis.cls?'selected':'')+'" data-action="visCls" data-n="'+i+'"><i class="vis-dot" style="background:'+visClassColor(i)+'"></i>'+(i<9?'<kbd>'+(i+1)+'</kbd>':'')+esc(c)+'</button>').join(''):'<span class="muted">Add a class above the image grid first.</span>')+
  '<span class="grow"></span><button class="soft" data-action="visEmpty" aria-pressed="'+!!im.empty+'" title="Mark that this image has none of your classes">'+(im.empty?icon('check')+' ':'')+'No objects</button>'+
  '<button class="soft" data-action="visBoxDrop"'+(vis.sel<0?' disabled':'')+'>Delete box</button><button class="soft danger" data-action="visImageDrop">Remove image</button></div>'+
  '<div class="vis-stage"><div class="vis-frame" style="aspect-ratio:'+im.w+'/'+im.h+'">'+(data?'<img src="'+data+'" alt="" draggable="false">':'<i class="spinner"></i>')+
  '<div class="vis-boxes">'+im.boxes.map((b,k)=>'<div class="vis-box'+(k===vis.sel?' sel':'')+'" data-k="'+k+'" style="left:'+((b[1]-b[3]/2)*100)+'%;top:'+((b[2]-b[4]/2)*100)+'%;width:'+(b[3]*100)+'%;height:'+(b[4]*100)+'%;--c:'+visClassColor(b[0])+'"><em>'+esc(s.classes[b[0]]||'?')+'</em></div>').join('')+'<div class="vis-draft" hidden></div></div></div></div>'+
  '<p class="vis-help">Drag on the image to draw a box for <b>'+esc(s.classes[vis.cls]||'a class')+'</b>. Click a box to select it, then press Delete or pick a class to change it. ← → move between images.'+(im.auto?' This image was auto-labelled; check the boxes.':'')+'</p>';
}
function paintVision(){if(page==='training'&&train.tab===VIS_TAB)paintTraining()}
function bindVision(){
 const on=(id,ev,fn)=>{const el=$('#'+id);if(el)el[ev]=e=>fn(el,e)};
 on('visSetName','oninput',el=>{vis.set.name=el.value;visSaveSoon()});
 on('visName','oninput',el=>vis.job.name=el.value);
 on('visClassNew','onkeydown',(el,e)=>{if(e.key!=='Enter')return;const v=el.value.trim();if(v&&!vis.set.classes.includes(v)){vis.set.classes.push(v);visSaveSoon();paintVision();$('#visClassNew')?.focus()}});
 const frame=panel.querySelector('.vis-frame');
 if(frame)frame.onmousedown=visDown;
 const add=panel.querySelector('[data-action=visAdd]');
 if(add){add.ondragover=e=>e.preventDefault();add.ondrop=e=>{e.preventDefault();visImport([...e.dataTransfer.files])}}
}
// Drawing and selecting boxes.
function visPoint(e,frame){const r=frame.getBoundingClientRect();return [Math.min(1,Math.max(0,(e.clientX-r.left)/r.width)),Math.min(1,Math.max(0,(e.clientY-r.top)/r.height))]}
function visDown(e){
 if(e.button!==0)return;
 const frame=e.currentTarget,box=e.target.closest('.vis-box');
 if(box){vis.sel=+box.dataset.k;const b=vis.set.images[vis.cur].boxes[vis.sel];vis.cls=b[0];paintVision();return}
 if(!vis.set.classes.length)return toast('Add a class first, for example car.');
 e.preventDefault();
 const start=visPoint(e,frame),draft=frame.querySelector('.vis-draft');
 const move=ev=>{const p=visPoint(ev,frame);const x=Math.min(p[0],start[0]),y=Math.min(p[1],start[1]);Object.assign(draft.style,{left:x*100+'%',top:y*100+'%',width:Math.abs(p[0]-start[0])*100+'%',height:Math.abs(p[1]-start[1])*100+'%','--c':visClassColor(vis.cls)});draft.style.setProperty('--c',visClassColor(vis.cls));draft.hidden=false};
 const up=ev=>{
  removeEventListener('mousemove',move);removeEventListener('mouseup',up);
  const p=visPoint(ev,frame),w=Math.abs(p[0]-start[0]),h=Math.abs(p[1]-start[1]);
  const r=frame.getBoundingClientRect();
  if(w*r.width<5||h*r.height<5){vis.sel=-1;paintVision();return}
  const im=vis.set.images[vis.cur];
  im.boxes.push([vis.cls,+((p[0]+start[0])/2).toFixed(5),+((p[1]+start[1])/2).toFixed(5),+w.toFixed(5),+h.toFixed(5)]);
  im.empty=false;delete im.auto;vis.sel=im.boxes.length-1;visSaveSoon();paintVision();
 };
 addEventListener('mousemove',move);addEventListener('mouseup',up);
}
document.addEventListener('keydown',e=>{
 if(page!=='training'||train.tab!==VIS_TAB||vis.view!=='label'||dialog.open||menu)return;
 if(e.target.matches('input,textarea'))return;
 const k=e.key;
 if(k==='ArrowRight'){e.preventDefault();actions.visNext()}
 else if(k==='ArrowLeft'){e.preventDefault();actions.visPrev()}
 else if((k==='Delete'||k==='Backspace')&&vis.sel>=0){e.preventDefault();actions.visBoxDrop()}
 else if(k==='Escape'){e.preventDefault();e.stopImmediatePropagation();if(vis.sel>=0){vis.sel=-1;paintVision()}else actions.visGrid()}
 else if(/^[1-9]$/.test(k)&&+k<=vis.set.classes.length)actions.visCls(+k-1);
},true);
// Import: images are resized to at most 1280 px; videos are sampled into frames.
function visJpeg(src,w,h,max,q=.9){
 const s=Math.min(1,max/Math.max(w,h)),c=document.createElement('canvas');
 c.width=Math.max(1,Math.round(w*s));c.height=Math.max(1,Math.round(h*s));
 const g=c.getContext('2d');g.fillStyle='#fff';g.fillRect(0,0,c.width,c.height);g.drawImage(src,0,0,c.width,c.height);
 return [c.toDataURL('image/jpeg',q),c.width,c.height];
}
let visSeq=0;
function visStore(src,w,h){
 const [data,W,H]=visJpeg(src,w,h,VIS_MAX),[thumb]=visJpeg(src,w,h,VIS_THUMB,.8);
 const file=Date.now().toString(36)+'-'+(visSeq++).toString(36)+'.jpg';
 send('vAdd',{id:vis.id,file,data,thumb});
 vis.set.images.push({file,w:W,h:H,boxes:[]});vis.set.thumbs.push(thumb);
 vis.imports.done++;
}
const visWait=(el,ev)=>new Promise((ok,bad)=>{el.addEventListener(ev,ok,{once:true});el.addEventListener('error',()=>bad(new Error('unreadable')),{once:true})});
async function visImport(files){
 files=files.filter(f=>/^(image|video)\//.test(f.type)||/\.(jpe?g|png|webp|bmp|gif|mp4|webm|mov|mkv)$/i.test(f.name));
 if(!files.length)return toast('Choose photos or videos.');
 vis.imports={done:0,name:''};const before=vis.set.images.length;let failed=0;
 for(const f of files){
  vis.imports.name=f.name;vis.imports.frames=false;paintVision();
  const url=URL.createObjectURL(f);
  try{
   if(f.type.startsWith('video/')||/\.(mp4|webm|mov|mkv)$/i.test(f.name)){
    vis.imports.frames=true;paintVision();
    const v=document.createElement('video');v.muted=true;v.preload='auto';v.src=url;
    await visWait(v,'loadedmetadata');
    const step=Math.max(1/vis.fps,v.duration/400);
    for(let t=0;t<v.duration;t+=step){v.currentTime=t;await visWait(v,'seeked');visStore(v,v.videoWidth,v.videoHeight);if(vis.imports.done%10===0)paintVision()}
   }else{
    const img=new Image();img.src=url;await visWait(img,'load');visStore(img,img.naturalWidth,img.naturalHeight);
   }
  }catch{failed++}
  URL.revokeObjectURL(url);
 }
 const added=vis.set.images.length-before;
 vis.imports=null;visFlush();paintVision();
 toast(added+' image'+(added===1?'':'s')+' added'+(failed?' · '+failed+' file'+(failed>1?'s':'')+' could not be read':''));
}
function visPickFiles(){
 const inp=document.createElement('input');inp.type='file';inp.multiple=true;inp.accept='image/*,video/*';
 inp.onchange=()=>visImport([...inp.files]);inp.click();
}
// Auto-label: run a YOLO model over unlabelled images and keep the classes this dataset uses.
function visAutoStart(model){
 const s=vis.set,todo=visRows().filter(([im])=>!visLabelled(im)).map(([im])=>im.file);
 if(!todo.length)return toast('Every image here already has labels.');
 const m=vis.models.find(x=>x.name===model);
 if(m&&!s.classes.length)s.classes=[...(m.classes||[])];
 vis.predict={done:0,total:todo.length,model,added:0,fixed:s.classes.length>0};visFlush();paintVision();
 send('vPredict',{id:vis.id,model,files:todo,conf:.35});
}
function visPred(e){
 const s=vis.set,P=vis.predict;if(!s||!P)return;
 const im=s.images.find(x=>x.file===e.image);P.done++;
 if(im&&!visLabelled(im)){
  for(const [name,cx,cy,w,h] of e.boxes){
   let i=s.classes.findIndex(c=>c.toLowerCase()===String(name).toLowerCase());
   if(i<0&&P.fixed)continue;
   if(i<0){s.classes.push(name);i=s.classes.length-1}
   im.boxes.push([i,cx,cy,w,h]);P.added++;
  }
  if(im.boxes.length)im.auto=true;
 }
 if(P.done%5===0||P.done===P.total){visSaveSoon();paintVision()}
}
function visEvent(e){
 switch(e.type){
 case 'vStatus':vis.ready=e.ready;vis.busy=e.busy;vis.sets=e.sets||[];vis.models=e.models||[];paintVision();return true;
 case 'vSet':if(e.data&&e.id===vis.wantOpen){vis.wantOpen='';vis.id=e.id;vis.set={classes:[],images:[],...e.data};vis.set.thumbs=e.data.thumbs||[];vis.view='set';vis.filter='all';vis.done=null;vis.job.name='';paintVision()}return true;
 case 'vImage':if(e.data){vis.img[e.file]=e.data;const keys=Object.keys(vis.img);if(keys.length>12)delete vis.img[keys[0]];if(vis.view==='label'&&vis.set?.images[vis.cur]?.file===e.file)paintVision()}return true;
 case 'vAdded':if(e.error)toast(e.error);return true;
 case 'vSetupProgress':if(sp.setup?.running&&!vis.setup?.running){spEvent(e);return true}vis.setup={running:true,text:e.text};if(page==='training'&&train.tab===VIS_TAB){const el=panel.querySelector('.pref .spinner+span small');if(el&&vis.view!=='label')el.textContent=e.text;else paintVision()}return true;
 case 'vSetupDone':
  vis.setup=e.error?{error:e.error}:null;vis.ready=!!e.ready;
  if(vis.autoOffline){vis.autoOffline=false;setOnline(false)}
  toast(e.error?'YOLO setup failed':'YOLO is ready. It now works offline.');send('vStatus');paintVision();return true;
 case 'vPredictProgress':if(e.kind==='pred')visPred(e);return true;
 case 'vPredictDone':{const P=vis.predict;vis.predict=null;visFlush();toast(e.error&&!e.cancelled?e.error:P?P.added+' boxes added to '+P.done+' images. Check them before training.':'Done');paintVision();return true}
 case 'vTrainProgress':
  vis.run={...vis.run,...e};
  if(e.kind==='epoch'){vis.run.batch=0}
  paintVision();return true;
 case 'vTrainDone':vis.run=null;vis.done=e.cancelled?null:e;toast(e.error?(e.cancelled?'Training stopped':'Training failed'):'Your YOLO model is ready');send('vStatus');paintVision();return true;
 case 'vExportDone':vis.exporting='';if(e.error)toast(e.error);else send('vSaveAs',{path:e.path});paintVision();return true;
 }
 return false;
}
Object.assign(actions,{
 visSetup:()=>{if(vis.setup?.running)return;vis.setup={running:true,text:'Starting'};if(!settings.online){vis.autoOffline=true;setOnline(true)}send('vSetup');paintVision()},
 visCreate:()=>{const id=dsId();vis.id=id;vis.set={name:'New image dataset',classes:[],images:[],thumbs:[],updated:Date.now()};vis.view='set';vis.done=null;vis.job.name='';visFlush();vis.sets.unshift({id,name:vis.set.name,images:0,labelled:0,classes:[]});paintVision()},
 visOpen:(_,el)=>{vis.wantOpen=el.dataset.key;send('vLoad',{id:el.dataset.key})},
 visBack:()=>{visFlush();vis.set=null;vis.id='';vis.view='list';send('vStatus');paintVision()},
 visDelete:(_,el)=>{const d=vis.sets.find(x=>x.id===el.dataset.key);vis.delId=el.dataset.key;modal('Delete image dataset?','<p>This permanently removes “'+esc(d?.name||'')+'” and its '+(d?.images||0)+' images from this PC.</p>'+buttons('visDeleteYes','Delete'))},
 visDeleteYes:()=>{dismiss();send('vRemove',{id:vis.delId})},
 visModelDelete:(_,el)=>{vis.delModel=el.dataset.key;modal('Delete YOLO model?','<p>This removes “'+esc(el.dataset.key)+'” and its exports from this PC.</p>'+buttons('visModelDeleteYes','Delete'))},
 visModelDeleteYes:()=>{dismiss();send('vModelRemove',{name:vis.delModel})},
 visClassDrop:n=>{
  const s=vis.set;s.classes.splice(n,1);
  for(const im of s.images)im.boxes=im.boxes.filter(b=>b[0]!==n).map(b=>[b[0]>n?b[0]-1:b[0],...b.slice(1)]);
  vis.cls=Math.min(vis.cls,Math.max(0,s.classes.length-1));visSaveSoon();paintVision();
 },
 visAdd:visPickFiles,
 visFilter:(_,el)=>openMenu(el,[{value:'all',label:'All images'},{value:'unlabelled',label:'Unlabelled'},{value:'labelled',label:'Labelled'},{value:'auto',label:'Auto-labelled, check them'},...(vis.set.classes.length?[{section:'Classes'}]:[]),...vis.set.classes.map(c=>({value:c,label:c}))].map(x=>({...x,selected:x.value===vis.filter})),it=>{vis.filter=it.value;paintVision()},{width:240}),
 visFps:(_,el)=>openMenu(el,[[2,'2 frames per second'],[1,'1 frame per second'],[0.5,'1 frame every 2 seconds'],[0.2,'1 frame every 5 seconds']].map(([v,l])=>({value:v,label:l,selected:v===vis.fps})),it=>{vis.fps=it.value;paintVision()},{width:240}),
 visAuto:(_,el)=>openMenu(el,[{value:'yolov8n',label:'YOLOv8n (80 common objects)',sub:'person, car, truck, dog, bottle… keeps only your classes',icon:'eye'},...vis.models.map(m=>({value:m.name,label:m.name,sub:(m.classes||[]).join(', '),icon:'cap'}))],it=>visAutoStart(it.value),{width:330}),
 visStop:()=>{send('vCancel');toast('Stopping…')},
 visLabel:n=>{vis.cur=n;vis.sel=-1;vis.view='label';paintVision();panel.scrollTop=0},
 visGrid:()=>{vis.view='set';vis.sel=-1;visFlush();paintVision()},
 visPrev:()=>{if(vis.cur>0){vis.cur--;vis.sel=-1;paintVision()}},
 visNext:()=>{if(vis.cur<vis.set.images.length-1){vis.cur++;vis.sel=-1;paintVision()}else toast('Last image')},
 visCls:n=>{vis.cls=n;const im=vis.set.images[vis.cur];if(vis.sel>=0&&im?.boxes[vis.sel]){im.boxes[vis.sel][0]=n;delete im.auto;visSaveSoon()}paintVision()},
 visBoxDrop:()=>{const im=vis.set.images[vis.cur];if(vis.sel<0)return;im.boxes.splice(vis.sel,1);vis.sel=-1;visSaveSoon();paintVision()},
 visEmpty:()=>{const im=vis.set.images[vis.cur];im.empty=!im.empty;if(im.empty){im.boxes=[];vis.sel=-1}delete im.auto;visSaveSoon();paintVision()},
 visImageDrop:()=>{
  const s=vis.set,im=s.images[vis.cur];send('vRemoveImage',{id:vis.id,file:im.file});
  s.images.splice(vis.cur,1);s.thumbs.splice(vis.cur,1);vis.sel=-1;
  if(!s.images.length)vis.view='set';else vis.cur=Math.min(vis.cur,s.images.length-1);
  visFlush();paintVision();
 },
 visOpt:(_,el)=>{
  const k=el.dataset.key,j=vis.job;
  const values={base:[['yolov8n','YOLOv8n · pretrained'],...vis.models.map(m=>[m.name,m.name+' · continue training'])],epochs:[10,20,30,50,100,150].map(n=>[n,n+' epochs']),imgsz:[[320,'320 px · fastest'],[480,'480 px'],[640,'640 px · standard'],[960,'960 px · small objects']]}[k];
  openMenu(el,values.map(([v,l])=>({value:v,label:l,selected:v===j[k]})),it=>{j[k]=it.value;paintVision()},{width:280});
 },
 visTrain:()=>{
  if(vis.run)return;visFlush();vis.done=null;vis.run={epochs:vis.job.epochs};
  const j=vis.job;send('vTrain',{id:vis.id,base:j.base,epochs:j.epochs,imgsz:j.imgsz,name:j.name||'yolo-model'});paintVision();
 },
 visExport:(_,el)=>{
  const name=el.dataset.key;
  openMenu(el,[{value:'pt',label:'PyTorch (.pt)',sub:'Ultralytics and Python',icon:'file'},{value:'onnx',label:'ONNX (.onnx)',sub:'ONNX Runtime, OpenCV, C#, C++, web',icon:'code'},{value:'torchscript',label:'TorchScript (.torchscript)',sub:'PyTorch C++ and mobile',icon:'code'}],
   it=>{vis.exporting=name;send('vExport',{name,format:it.value});paintVision()},{width:300});
 }
});
