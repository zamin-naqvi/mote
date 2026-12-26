// Privacy policy, terms and the first-run agreement. Texts come from PRIVACY.md, TERMS.md and THIRD_PARTY_NOTICES.md.
/*LEGALDATA*/
function legalDoc(key){
 const titles={privacy:'Privacy policy',terms:'Terms of use',notices:'Third-party notices'};
 modal(titles[key],'<div class="md legal">'+markdown(LEGAL[key].replace(/^# .*\n/,''))+'</div>','legal');
 dialog.classList.add('wide');
}
const termPoints=[
 ['lock','Everything stays on your PC','Chats, images, voice and files are processed locally. Nothing is sent to us, and we cannot see or control what you do.'],
 ['download','Models come from third parties','Mote only helps you download models you choose from Hugging Face and GitHub. We do not make, host or review them. Each has its own license.'],
 ['shield','You are responsible for your use','What you download, generate, share or do with Mote is up to you and must follow the law and each model’s license.'],
 ['alert','AI can be wrong','Answers, images and speech can be inaccurate or offensive. Check anything important before you rely on it.']
];
function showTerms(first){
 modal('Welcome to Mote','<div class="terms">'+
  '<p class="terms-lead">Mote is a private AI app that runs <b>entirely on your computer</b>. Before you start, please read and accept how it works.</p>'+
  '<div class="terms-grid">'+termPoints.map(([ic,t,d])=>'<div class="term"><i>'+icon(ic)+'</i><span><b>'+t+'</b><small>'+d+'</small></span></div>').join('')+'</div>'+
  '<div class="terms-links"><button class="soft" data-action="legal" data-key="terms">'+icon('file')+' Terms of use</button><button class="soft" data-action="legal" data-key="privacy">'+icon('lock')+' Privacy policy</button></div>'+
  '<button class="checkline" id="termsOk" role="checkbox" aria-checked="false" data-action="toggleTerms"><i class="box">'+icon('check')+'</i><span>I have read and agree to the Terms of use and Privacy policy. I understand that the models I download and everything I do with Mote are my own responsibility.</span></button>'+
  '<div class="dialog-buttons">'+(first?'<button data-action="close">Quit</button>':'<button data-action="dismiss">Close</button>')+'<button class="primary" id="termsGo" data-action="acceptTerms" disabled>Agree and continue</button></div></div>','terms');
 dialog.classList.add('terms-dialog');
}
// The agreement must be accepted before first use.
dialog.addEventListener('close',()=>{
 dialog.classList.remove('wide','terms-dialog');
 if((settings.terms||0)<TERMS_VERSION)setTimeout(()=>{if(!dialog.open&&(settings.terms||0)<TERMS_VERSION)showTerms(true)},50);
});
Object.assign(actions,{
 legal:(_,el)=>{const back=popup==='terms';legalDoc(el.dataset.key);if(back)$('#body').insertAdjacentHTML('beforeend','<div class="dialog-buttons"><button class="primary" data-action="termsBack">Back</button></div>')},
 termsBack:()=>showTerms((settings.terms||0)<TERMS_VERSION),
 toggleTerms:(_,el)=>{const on=el.getAttribute('aria-checked')!=='true';el.setAttribute('aria-checked',on);$('#termsGo').disabled=!on},
 acceptTerms:()=>{if($('#termsOk')?.getAttribute('aria-checked')!=='true')return;settings.terms=TERMS_VERSION;settings.termsAt=new Date().toISOString();save();dismiss();input.focus()},
 showTerms:()=>showTerms(false)
});
