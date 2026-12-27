// Custom dropdown menus: one popover at a time, anchored to a button,
// with keyboard navigation (arrows, Home/End, Enter, Esc), type-to-search and auto flip.
let menu=null;
function closeMenu(){
 if(!menu)return;
 const {el,anchor}=menu;menu=null;
 anchor.classList.remove('open');anchor.setAttribute('aria-expanded','false');
 el.classList.add('closing');setTimeout(()=>el.remove(),120);
}
function menuRow(it,i){
 if(it.section)return '<div class="menu-section">'+esc(it.section)+'</div>';
 if(it.sep)return '<div class="menu-sep"></div>';
 return '<button class="menu-item'+(it.selected?' selected':'')+(it.accent?' accent-'+it.accent:'')+'" role="option" aria-selected="'+!!it.selected+'" data-i="'+i+'"'+(it.disabled?' disabled':'')+' data-text="'+esc((it.label+' '+(it.sub||'')+' '+(it.badge||'')).toLowerCase())+'">'+
  (it.icon?'<i class="menu-icon">'+icon(it.icon)+'</i>':'')+'<span class="menu-text"><b>'+esc(it.label)+'</b>'+(it.sub?'<small>'+esc(it.sub)+'</small>':'')+'</span>'+
  (it.badges||[]).map(b=>'<em class="menu-badge '+(b[1]||'')+'">'+esc(b[0])+'</em>').join('')+
  (it.badge?'<em class="menu-badge">'+esc(it.badge)+'</em>':'')+(it.selected?'<i class="menu-check">'+icon('check')+'</i>':'')+'</button>';
}
function openMenu(anchor,items,onPick,opts={}){
 if(menu?.anchor===anchor){closeMenu();return}
 closeMenu();
 const el=document.createElement('div');
 el.className='menu'+(opts.cls?' '+opts.cls:'');el.setAttribute('role','listbox');
 const searchable=opts.search&&items.filter(i=>!i.section&&!i.sep).length>6;
 el.innerHTML=(searchable?'<div class="menu-search">'+icon('search')+'<input placeholder="'+esc(opts.search)+'" spellcheck="false"></div>':'')+
  '<div class="menu-list">'+items.map(menuRow).join('')+'<div class="menu-empty" hidden>No matches</div></div>'+(opts.footer?'<div class="menu-foot">'+opts.footer.map((it,i)=>menuRow(it,'f'+i)).join('')+'</div>':'');
 document.body.append(el);
 const list=el.querySelector('.menu-list');
 const r=anchor.getBoundingClientRect(),top0=(document.querySelector('header')?.getBoundingClientRect().bottom||0)+6;
 el.style.width=Math.min(Math.max(opts.width||0,r.width,180),innerWidth-16)+'px';
 const below=innerHeight-r.bottom-12,above=r.top-top0,up=below<320&&above>below;
 el.style.maxHeight=Math.min(up?above:below,opts.maxHeight||520)+'px';
 const w=el.offsetWidth,h=el.offsetHeight;
 const center=r.left+r.width/2-w/2;
 const left=Math.max(8,Math.min(opts.align==='end'?r.right-w:opts.align==='center'?center:r.left,innerWidth-w-8));
 el.style.left=left+'px';
 el.style.top=(up?r.top-h-6:r.bottom+6)+'px';
 el.classList.add(up?'up':'down');
 anchor.classList.add('open');anchor.setAttribute('aria-expanded','true');
 menu={el,anchor};
 const all=[...items,...(opts.footer||[])];
 const pickBtn=b=>{if(!b||b.disabled)return;closeMenu();anchor.focus({preventScroll:true});const i=b.dataset.i;onPick(i[0]==='f'?opts.footer[+i.slice(1)]:items[+i])};
 const search=el.querySelector('.menu-search input');
 if(search){
  search.oninput=()=>{
   const q=search.value.trim().toLowerCase();let shown=0;
   list.querySelectorAll('.menu-item').forEach(b=>{const hit=!q||q.split(/\s+/).every(w=>b.dataset.text.includes(w));b.hidden=!hit;shown+=hit});
   list.querySelectorAll('.menu-section,.menu-sep').forEach(s=>s.hidden=!!q);
   list.querySelector('.menu-empty').hidden=shown>0;
  };
  search.onkeydown=e=>{
   if(e.key==='ArrowDown'){e.preventDefault();list.querySelector('.menu-item:not([hidden]):not([disabled])')?.focus()}
   else if(e.key==='Enter'){e.preventDefault();pickBtn(list.querySelector('.menu-item:not([hidden]):not([disabled])'))}
   else if(e.key==='Escape'){e.preventDefault();e.stopPropagation();closeMenu();anchor.focus()}
  };
 }
 const sel=list.querySelector('.menu-item.selected:not([disabled])');
 sel?.scrollIntoView({block:'center'});
 (search||sel||list.querySelector('.menu-item:not([disabled])'))?.focus({preventScroll:true});
 el.addEventListener('click',e=>pickBtn(e.target.closest('.menu-item')));
 el.addEventListener('keydown',e=>{
  if(e.target===search)return;
  const btns=[...el.querySelectorAll('.menu-item:not([disabled]):not([hidden])')],i=btns.indexOf(document.activeElement);
  const go=n=>{e.preventDefault();btns[(n+btns.length)%btns.length]?.focus()};
  if(e.key==='ArrowDown')go(i+1);else if(e.key==='ArrowUp'){if(i<=0&&search){e.preventDefault();search.focus()}else go(i-1)}
  else if(e.key==='Home')go(0);else if(e.key==='End')go(btns.length-1);
  else if(e.key==='Escape'||e.key==='Tab'){e.preventDefault();e.stopPropagation();closeMenu();anchor.focus()}
  else if(search&&e.key.length===1&&!e.ctrlKey){search.focus()}
  else if(e.key.length===1){const k=e.key.toLowerCase(),hit=btns.slice(i+1).concat(btns.slice(0,i+1)).find(b=>b.textContent.trim().toLowerCase().startsWith(k));hit?.focus()}
 });
}
document.addEventListener('mousedown',e=>{if(menu&&!menu.el.contains(e.target)&&!menu.anchor.contains(e.target))closeMenu()},true);
document.addEventListener('scroll',e=>{if(menu&&!menu.el.contains(e.target))closeMenu()},true);
addEventListener('resize',closeMenu);addEventListener('blur',closeMenu);
