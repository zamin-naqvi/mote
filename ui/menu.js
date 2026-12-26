// Custom dropdown menus: one popover at a time, anchored to a button,
// with keyboard navigation (arrows, Home/End, Enter, Esc) and auto flip.
let menu=null;
function closeMenu(){
 if(!menu)return;
 const {el,anchor}=menu;menu=null;
 anchor.classList.remove('open');anchor.setAttribute('aria-expanded','false');
 el.classList.add('closing');setTimeout(()=>el.remove(),120);
}
function openMenu(anchor,items,onPick,opts={}){
 if(menu?.anchor===anchor){closeMenu();return}
 closeMenu();
 const el=document.createElement('div');
 el.className='menu'+(opts.cls?' '+opts.cls:'');el.setAttribute('role','listbox');
 el.innerHTML=items.map((it,i)=>it.section?'<div class="menu-section">'+esc(it.section)+'</div>':it.sep?'<div class="menu-sep"></div>':
  '<button class="menu-item'+(it.selected?' selected':'')+(it.accent?' accent-'+it.accent:'')+'" role="option" aria-selected="'+!!it.selected+'" data-i="'+i+'"'+(it.disabled?' disabled':'')+'>'+
  (it.icon?'<i class="menu-icon">'+icon(it.icon)+'</i>':'')+'<span class="menu-text"><b>'+esc(it.label)+'</b>'+(it.sub?'<small>'+esc(it.sub)+'</small>':'')+'</span>'+
  (it.badge?'<em class="menu-badge">'+esc(it.badge)+'</em>':'')+(it.selected?'<i class="menu-check">'+icon('check')+'</i>':'')+'</button>').join('');
 document.body.append(el);
 const r=anchor.getBoundingClientRect();
 el.style.minWidth=Math.max(opts.width||0,r.width,170)+'px';
 const h=el.offsetHeight,below=innerHeight-r.bottom-10,above=r.top-10,up=h>below&&above>below;
 el.style.maxHeight=Math.min(up?above:below,440)+'px';
 const w=el.offsetWidth;
 const left=Math.max(8,Math.min(opts.align==='end'?r.right-w:r.left,innerWidth-w-8));
 el.style.left=left+'px';
 el.style.top=(up?r.top-Math.min(h,above)-6:r.bottom+6)+'px';
 el.classList.add(up?'up':'down');
 anchor.classList.add('open');anchor.setAttribute('aria-expanded','true');
 menu={el,anchor};
 const first=el.querySelector('.menu-item.selected:not([disabled])')||el.querySelector('.menu-item:not([disabled])');
 first?.focus({preventScroll:true});first?.scrollIntoView({block:'nearest'});
 el.addEventListener('click',e=>{
  const b=e.target.closest('.menu-item');if(!b||b.disabled)return;
  closeMenu();anchor.focus({preventScroll:true});onPick(items[+b.dataset.i]);
 });
 el.addEventListener('keydown',e=>{
  const list=[...el.querySelectorAll('.menu-item:not([disabled])')],i=list.indexOf(document.activeElement);
  const go=n=>{e.preventDefault();list[(n+list.length)%list.length]?.focus()};
  if(e.key==='ArrowDown')go(i+1);else if(e.key==='ArrowUp')go(i-1);
  else if(e.key==='Home')go(0);else if(e.key==='End')go(list.length-1);
  else if(e.key==='Escape'||e.key==='Tab'){e.preventDefault();e.stopPropagation();closeMenu();anchor.focus()}
  else if(e.key.length===1){const k=e.key.toLowerCase(),hit=list.slice(i+1).concat(list.slice(0,i+1)).find(b=>b.textContent.trim().toLowerCase().startsWith(k));hit?.focus()}
 });
}
document.addEventListener('mousedown',e=>{if(menu&&!menu.el.contains(e.target)&&!menu.anchor.contains(e.target))closeMenu()},true);
document.addEventListener('scroll',e=>{if(menu&&!menu.el.contains(e.target))closeMenu()},true);
addEventListener('resize',closeMenu);addEventListener('blur',closeMenu);
