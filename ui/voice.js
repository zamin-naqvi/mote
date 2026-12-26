// Tap the mic, speak, and Mote transcribes offline with whisper.cpp.
let voiceState='idle',whisper=[],voiceLevel=0,levelTarget=0,levelFrame=0;
const composer=$('#composer'),mic=$('#mic');
mic.innerHTML='<span class="mic-glyph">'+icon('mic')+'</span><span class="wave">'+'<i></i>'.repeat(5)+'</span>';
const voiceLanguages=[['en','English'],['auto','Detect automatically'],['ur','Urdu'],['hi','Hindi'],['ar','Arabic'],['es','Spanish'],['fr','French'],['de','German'],['pt','Portuguese'],['it','Italian'],['tr','Turkish'],['ru','Russian'],['zh','Chinese'],['ja','Japanese'],['ko','Korean'],['id','Indonesian'],['bn','Bengali']];
const voiceCommands=[
 [/^(start )?(a )?new (chat|conversation)$/,'new','New chat'],
 [/^(stop|stop (generating|it|that)|cancel)$/,'stopReply','Stopped'],
 [/^(send|send it|send (the )?message|submit)$/,'send','Sent'],
 [/^(clear|clear (it|that|the message|message)|delete (it|that))$/,'clearInput','Cleared'],
 [/^(dark mode|switch to dark( mode)?|turn on dark mode)$/,'darkMode','Dark mode'],
 [/^(light mode|switch to light( mode)?|turn on light mode)$/,'lightMode','Light mode'],
 [/^(open )?settings$/,'settings','Settings'],
 [/^(open )?(the )?model(s| library)$/,'models','Model library'],
 [/^search( chats)?$/,'search','Search'],
 [/^(new )?temporary chat$/,'private','Temporary chat'],
 [/^(copy|copy (that|it|the reply|reply|answer))$/,'copyLast','Copied'],
 [/^(try again|regenerate|retry)$/,'retry','Regenerating'],
 [/^(go )?back$/,'back','Back']
];
function setVoice(state){
 voiceState=state;
 composer.classList.toggle('listening',state==='listening'||state==='starting');
 composer.classList.toggle('transcribing',state==='transcribing');
 mic.classList.toggle('on',state!=='idle');
 mic.title=state==='idle'?'Voice input (Ctrl+M)':state==='transcribing'?'Transcribing…':'Stop listening (Ctrl+M)';
 mic.setAttribute('aria-pressed',state!=='idle');
 input.placeholder=state==='listening'?'Listening… speak now':state==='starting'?'Starting microphone…':state==='transcribing'?'Transcribing…':'Ask anything…';
 if(state==='idle'){levelTarget=0}
 if(!levelFrame)levelFrame=requestAnimationFrame(animateLevel);
}
function animateLevel(){
 voiceLevel+=(levelTarget-voiceLevel)*.25;
 composer.style.setProperty('--level',voiceLevel.toFixed(3));
 mic.style.setProperty('--level',voiceLevel.toFixed(3));
 levelFrame=voiceState==='idle'&&voiceLevel<.01?0:requestAnimationFrame(animateLevel);
}
function toggleVoice(){
 if(voiceState==='listening'||voiceState==='starting')return send('voiceStop');
 if(voiceState==='transcribing')return;
 if(!whisper.length)return toast('No Whisper model found in models\\whisper.');
 setVoice('starting');
 send('voice',{language:settings.voiceLang,model:settings.voiceModel||whisper[0].path,silence:settings.silence});
}
function runCommand(text){
 if(!settings.voiceCommands)return false;
 const phrase=text.toLowerCase().replace(/^(hey |ok |okay )?mote[,. ]*/,'').replace(/[.!?,]/g,'').trim();
 const hit=voiceCommands.find(([re])=>re.test(phrase));
 if(!hit)return false;
 const [,action,label]=hit;
 if(action==='send'&&!input.value.trim()&&!attachment)return false;
 toast('Voice command · '+label);
 act(action);
 return true;
}
function voiceEvent(e){
 switch(e.type){
 case 'voiceState':setVoice(e.state);return true;
 case 'voiceLevel':levelTarget=e.level;return true;
 case 'voiceEnd':{
  setVoice('idle');
  if(e.error){toast(e.error);return true}
  const text=(e.text||'').trim();
  if(!text)return true;
  if(runCommand(text))return true;
  if(page)backChat();
  const gap=input.value&&!/\s$/.test(input.value)?' ':'';
  input.value+=gap+text;resize();input.focus();
  if(settings.voiceSend&&!busy)submit();
  return true;
 }
 }
 return false;
}
Object.assign(actions,{
 voice:toggleVoice,
 stopReply:()=>{if(busy)submit()},
 clearInput:()=>{input.value='';resize();input.focus()},
 darkMode:()=>{settings.theme='dark';save();applyStyle()},
 lightMode:()=>{settings.theme='light';save();applyStyle()},
 copyLast:()=>{const n=current?.messages.findLastIndex(m=>m.role==='assistant'&&m.content);if(n>=0)actions.copy(n)}
});
