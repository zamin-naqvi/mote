// Pack descriptions, manifests and "how well will it run here" estimates.
const kokoroVoices=[
 [3,'Heart','US · warm female'],[2,'Bella','US · bright female'],[6,'Nicole','US · soft female'],[9,'Sarah','US · clear female'],[10,'Sky','US · young female'],[7,'Nova','US · calm female'],
 [11,'Adam','US · deep male'],[16,'Michael','US · friendly male'],[13,'Eric','US · steady male'],[15,'Liam','US · young male'],[17,'Onyx','US · low male'],[18,'Puck','US · playful male'],
 [21,'Emma','UK · female','gb'],[22,'Isabella','UK · female','gb'],[20,'Alice','UK · female','gb'],[23,'Lily','UK · female','gb'],
 [26,'George','UK · male','gb'],[27,'Lewis','UK · male','gb'],[24,'Daniel','UK · male','gb'],[25,'Fable','UK · storyteller male','gb'],
 [47,'Xiaoxiao','Chinese · female','zh'],[45,'Xiaobei','Chinese · female','zh'],[50,'Yunxi','Chinese · male','zh'],[52,'Yunyang','Chinese · male','zh']
];
const kokoroManifest=(dir,model)=>({name:'',args:{'--kokoro-model':dir+'/'+model,'--kokoro-voices':dir+'/voices.bin','--kokoro-tokens':dir+'/tokens.txt','--kokoro-lexicon':dir+'/lexicon-us-en.txt'},
 lexicons:{gb:dir+'/lexicon-gb-en.txt',zh:dir+'/lexicon-us-en.txt,'+dir+'/lexicon-zh.txt'},speakers:kokoroVoices});
const packInfo={
 vision:{
  'qwen3vl-4b':{name:'Qwen3-VL 4B',tag:'Best pick',desc:'Reads photos, screenshots, charts and text in images well. The best balance on a laptop.'},
  'qwen3vl-8b':{name:'Qwen3-VL 8B',tag:'Most accurate',desc:'The most accurate at reading and reasoning about images. Needs about 7 GB of free RAM.'},
  'qwen3vl-2b':{name:'Qwen3-VL 2B',tag:'Fastest',desc:'Light and quick for everyday image questions.'},
  'qwen25vl-7b':{name:'Qwen2.5-VL 7B',desc:'Strong at documents, screenshots and finding details.'},
  'qwen25vl-3b':{name:'Qwen2.5-VL 3B',desc:'Small and reliable for describing images.'},
  'gemma3-4b':{name:'Gemma 3 4B',desc:'Describes photos well and writes natural captions.',rename:{'mmproj-model-f16.gguf':'mmproj-gemma-3-4b-it-f16.gguf'}}
 },
 image:{
  'sd-turbo':{name:'SD-Turbo',tag:'Fastest',desc:'Pictures in seconds, even without a strong GPU. 512 × 512.',ram:3,speed:1,
   manifest:{name:'SD-Turbo',args:{'-m':'sd_turbo-f16-q8_0.gguf'},defaults:{steps:2,cfg:1,width:512,height:512,sampler:'euler_a'},sizes:[512],negative:false}},
  'z-image-turbo':{name:'Z-Image Turbo',tag:'Best quality',desc:'Photoreal images and readable text in pictures. Slower on laptops.',ram:8,speed:3,
   manifest:{name:'Z-Image Turbo',args:{'--diffusion-model':'z_image_turbo-Q3_K.gguf','--llm':'Qwen3-4B-Instruct-2507-Q4_K_M.gguf','--vae':'ae.safetensors'},flags:['--offload-to-cpu'],defaults:{steps:8,cfg:1,width:768,height:768,sampler:'euler'},sizes:[512,768,1024],negative:false}},
  'flux-schnell':{name:'FLUX.1 schnell',desc:'Excellent detail and composition in 4 steps. Heavy: about 12 GB of RAM.',ram:12,speed:4,
   manifest:{name:'FLUX.1 schnell',args:{'--diffusion-model':'flux1-schnell-Q4_0.gguf','--t5xxl':'t5xxl-Q4_K.gguf','--clip_l':'clip_l-Q8_0.gguf','--vae':'ae-f16.gguf'},flags:['--clip-on-cpu','--offload-to-cpu'],defaults:{steps:4,cfg:1,width:768,height:768,sampler:'euler'},sizes:[512,768,1024],negative:false}},
  'sd15':{name:'Stable Diffusion 1.5',tag:'Classic',desc:'The classic model, with negative prompts. Good for art styles.',ram:3,speed:2,
   manifest:{name:'Stable Diffusion 1.5',args:{'-m':'stable-diffusion-v1-5-pruned-emaonly-Q8_0.gguf'},defaults:{steps:20,cfg:7,width:512,height:512,sampler:'euler_a'},sizes:[512,768],negative:true}}
 },
 voice:{
  'kokoro':{name:'Kokoro',tag:'Best pick',desc:'Natural, expressive voices in US and UK English, plus Chinese. 24 voices, 126 MB.',
   manifest:{...kokoroManifest('kokoro-int8-multi-lang-v1_0','model.int8.onnx'),name:'Kokoro'}},
  'kokoro-hq':{name:'Kokoro HQ',desc:'The same voices at full precision. Slightly cleaner sound, 3x larger.',
   manifest:{...kokoroManifest('kokoro-multi-lang-v1_0','model.onnx'),name:'Kokoro HQ'}}
 }
};
// Rough speed for LLMs: memory bandwidth divided by model size.
function fit(kind,id){
 const files=PACK_FILES[kind][id],size=files.reduce((a,f)=>a+f.size,0),gb=size/1e9;
 const free=(available||8e9)/1e9,gpu=settings.gpu&&devices[0];
 if(kind==='voice')return {size,label:'Runs smoothly',tier:'good'};
 if(kind==='image'){
  const info=packInfo.image[id];
  if(info.ram>free+1)return {size,label:'Needs about '+info.ram+' GB of free RAM',tier:'bad'};
  const slow=gpu?info.speed>=3:info.speed>=2;
  return {size,label:info.speed===1?'Fast on this PC':slow?'Works, but slow on this PC':'Runs well on this PC',tier:info.speed===1?'good':slow?'mid':'good'};
 }
 const need=gb*1.2+1.2;
 if(need>free)return {size,label:'Too big for the free RAM right now',tier:'bad'};
 // The projector runs once per image; reply speed depends on the main model only.
 const tps=(gpu?28:18)/(files[0].size/1e9);
 return {size,tps,label:tps>=10?'Runs smoothly on this PC':tps>=5?'Usable, a little slow':'Slow on this PC',tier:tps>=10?'good':tps>=5?'mid':'bad'};
}
function packQueueItems(kind,id){
 const info=packInfo[kind][id];
 return PACK_FILES[kind][id].map(f=>{
  const item={file:info.rename?.[f.file]||f.file,url:f.url,size:f.size,hash:f.hash,repo:'',rev:'',pack:kind+'/'+id,label:info.name};
  if(kind!=='vision'){item.dest=kind+'/'+id;item.manifest=info.manifest}
  if(f.file.endsWith('.tar.bz2'))item.extract=true;
  return item;
 });
}
let installedPacks={image:[],voice:[]};
function packState(kind,id){
 if(kind==='vision'){
  const names=PACK_FILES.vision[id].map(f=>(packInfo.vision[id].rename?.[f.file]||f.file).replace(/\.gguf$/i,''));
  if(names.every(n=>models.some(m=>m.name===n)))return 'installed';
 }else if(installedPacks[kind].some(p=>p.id===id&&p.ready))return 'installed';
 if(queue.some(q=>q.pack===kind+'/'+id))return 'queued';
 return '';
}
function getPack(kind,id){
 if(!settings.online)return modal('Download '+packInfo[kind][id].name+'?','<p>Mote is in offline mode. Downloading needs the internet for a moment; chats stay on this PC either way. Mote will go back offline when the download finishes.</p>'+buttons('confirmPack','Allow and download'),'pack:'+kind+'/'+id);
 for(const item of packQueueItems(kind,id))if(!queue.some(q=>q.hash===item.hash&&q.dest===item.dest))queue.push(item);
 save();startNext();toast(packInfo[kind][id].name+' added to downloads');
 if(page==='models')paintLibrary();
}
