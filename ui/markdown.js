// Markdown renderer. All text is escaped first; only known constructs become HTML.
// Supports nested lists, task lists, tables with alignment, callouts, math (KaTeX),
// footnote marks, links and syntax-colored code blocks.
const langAlias={js:'javascript',jsx:'javascript',mjs:'javascript',cjs:'javascript',ts:'typescript',tsx:'typescript',py:'python',rs:'rust',rb:'ruby',sh:'bash',zsh:'bash',shell:'bash',console:'bash',ps:'powershell',ps1:'powershell',pwsh:'powershell',yml:'yaml',htm:'html',xhtml:'html',svg:'xml',vue:'html','c++':'cpp',cc:'cpp',hpp:'cpp',h:'c','c#':'csharp',cs:'csharp',kt:'kotlin',kts:'kotlin',golang:'go',md:'markdown',patch:'diff',scss:'css',less:'css',sass:'css',jsonc:'json',json5:'json',psql:'sql',mysql:'sql',sqlite:'sql',tex:'latex',dockerfile:'docker',make:'makefile',mk:'makefile',bat:'batch',cmd:'batch',text:'',txt:'',plaintext:'',output:''};
const langExt={javascript:'js',typescript:'ts',python:'py',rust:'rs',ruby:'rb',bash:'sh',powershell:'ps1',yaml:'yml',html:'html',xml:'xml',cpp:'cpp',c:'c',csharp:'cs',java:'java',kotlin:'kt',go:'go',swift:'swift',php:'php',sql:'sql',css:'css',json:'json',markdown:'md',diff:'diff',latex:'tex',toml:'toml',lua:'lua',dart:'dart',scala:'scala',r:'r',batch:'bat',makefile:'mk',docker:'Dockerfile',haskell:'hs',elixir:'ex',zig:'zig',julia:'jl',perl:'pl',ini:'ini'};
const family=l=>/^(python|ruby|bash|powershell|yaml|toml|r|perl|makefile|docker|ini|elixir|julia|nim|coffeescript|crystal)$/.test(l)?'hash':l==='sql'?'sql':/^(css)$/.test(l)?'css':/^(html|xml)$/.test(l)?'markup':l==='json'?'json':l==='diff'?'diff':/^(markdown|latex|csv|log|)$/.test(l)?'plain':l==='batch'?'batch':'clike';
const kw=new Set(('abstract and as assert async await auto base begin bool boolean break byte case catch char class const constexpr continue crate debugger declare def default defer del delegate delete do done double dyn elif else elsif end ensure enum esac eval except explicit export extends extern false fi final finally fixed float fn for foreach friend from func function get global go goto guard if impl implements import in include inline instanceof int interface internal is lambda let local long loop macro match mod module move mut namespace native new nil none nonlocal not null object of operator or out override package param pass private protected pub public raise readonly record ref register rescue return sealed select self set short signed sizeof static struct super switch synchronized template then this throw throws trait transient true try type typedef typename typeof union unless unsafe unsigned until use using val var virtual void volatile when where while with yield None True False Self println print printf console std string number any never unknown bigint symbol u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64 str echo cd export source sudo function param begin process').split(' '));
const sqlKw=new Set('select from where and or not insert into values update set delete create table index view drop alter add column primary key foreign references join left right inner outer full on group by order having limit offset as distinct union all exists in is null like between case when then else end with returning default unique check constraint asc desc count sum avg min max begin commit rollback transaction int integer varchar text boolean date timestamp serial if'.split(' '));
const S=(r,c)=>[r,c];
const STR=[S(/"(?:\\[\s\S]|[^"\\\n])*"?/,'ts'),S(/'(?:\\[\s\S]|[^'\\\n])*'?/,'ts')];
const NUM=S(/\b(?:0x[\da-f_]+|0b[01_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:e[+-]?\d+)?)(?:[a-z]\w*)?\b/,'tn');
const rules={
 clike:[S(/\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/,'tc'),S(/`(?:\\[\s\S]|[^`\\])*`?/,'ts'),...STR,S(/#!?\[[^\]\n]*\]|^\s*#\s*[a-z]+\b[^\n]*|@[\w.]+/,'tm'),NUM],
 hash:[S(/"""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)/,'ts'),S(/#[^\n]*/,'tc'),S(/<#[\s\S]*?(?:#>|$)/,'tc'),...STR,S(/\$\{[^}\n]*\}|\$[\w@*#?]+|@[\w.]+/,'tm'),NUM],
 sql:[S(/--[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/,'tc'),...STR,NUM],
 css:[S(/\/\*[\s\S]*?(?:\*\/|$)/,'tc'),...STR,S(/#[\da-f]{3,8}\b/,'tn'),S(/@[\w-]+/,'tk'),S(/[\w-]+(?=\s*:[^:])/,'tp'),S(/-?\d*\.?\d+(?:px|em|rem|vh|vw|%|s|ms|deg|fr)?\b/,'tn')],
 markup:[S(/<!--[\s\S]*?(?:-->|$)/,'tc'),S(/<\/?[\w:-]+|\/?>/,'tk'),S(/[\w:-]+(?==)/,'tp'),...STR],
 json:[S(/"(?:\\.|[^"\\\n])*"(?=\s*:)/,'tp'),...STR,NUM],
 batch:[S(/^\s*(?:rem\b|::)[^\n]*/,'tc'),...STR,S(/%[\w~]+%?|!\w+!/,'tm'),NUM],
 plain:[]
};
const compiled={};
function tokenizer(fam){
 if(compiled[fam])return compiled[fam];
 const list=[...rules[fam]];
 if(fam!=='plain'&&fam!=='markup')list.push(S(/[A-Za-z_$][\w$]*(?=\s*\()/,'tf'),S(/[A-Za-z_$][\w$]*/,'id'));
 return compiled[fam]={re:new RegExp(list.map(([r])=>'('+r.source+')').join('|'),'gim'),classes:list.map(([,c])=>c)};
}
const tag=(cls,t)=>t.split('\n').map(p=>p?'<i class="'+cls+'">'+esc(p)+'</i>':'').join('\n');
function highlight(code,lang){
 const fam=family(lang);
 if(fam==='diff')return code.split('\n').map(l=>/^\+/.test(l)?tag('da',l):/^-/.test(l)?tag('dd',l):/^@@/.test(l)?tag('tm',l):esc(l)).join('\n');
 if(fam==='plain')return esc(code);
 const {re,classes}=tokenizer(fam);
 let out='',last=0,m;re.lastIndex=0;
 while((m=re.exec(code))){
  if(!m[0]){re.lastIndex++;continue}
  out+=esc(code.slice(last,m.index));last=re.lastIndex;
  const g=m.findIndex((v,i)=>i>0&&v!==undefined)-1;let cls=classes[g];
  if(cls==='id'||cls==='tf'){
   const w=m[0];
   if(fam==='sql'?sqlKw.has(w.toLowerCase()):kw.has(w))cls='tk';
   else if(cls==='id')cls=/^[A-Z][a-z]\w*$/.test(w)?'tt':'';
  }
  out+=cls?tag(cls,m[0]):esc(m[0]);
 }
 return out+esc(code.slice(last));
}
function codeBlock(code,info,closed=true){
 const raw=(info||'').toLowerCase();
 const lang=raw in langAlias?langAlias[raw]:raw;
 const lines=code.split('\n');
 const body=highlight(code,lang).split('\n').map(l=>'<span class="ln">'+(l||' ')+'</span>').join('');
 return '<div class="code'+(lines.length>3?' numbered':'')+(closed?'':' open')+'" data-lang="'+esc(lang)+'"><div class="code-head"><span>'+esc(info||'code')+'</span><span class="code-tools">'+
  '<button class="code-wrap" title="Wrap long lines">'+icon('wrap')+'</button>'+
  '<button class="code-save" title="Save to a file">'+icon('download')+'</button>'+
  '<button class="copy-code" title="Copy code">'+icon('copy')+'<b>Copy</b></button></span></div><pre>'+body+'</pre></div>';
}
let katexState='';
function katexReady(){katexState='ready';mdCache.clear();if(current&&!busy)renderThread();else if(working)live.stable='';if(popup==='legal'||page)chromeUI()}
function tex(src,display){
 if(typeof katex==='undefined'){
  if(!katexState){katexState='loading';send('katex')}
  return '<code class="tex-wait'+(display?' block':'')+'">'+esc(src)+'</code>';
 }
 try{return katex.renderToString(src,{displayMode:display,throwOnError:false,strict:'ignore',trust:false,output:'html'})}
 catch{return '<code>'+esc(src)+'</code>'}
}
function inline(s){
 const keep=[],hold=h=>'\u0001'+(keep.push(h)-1)+'\u0002';
 s=s.replace(/(`+)(?!`)([\s\S]*?[^`])\1(?!`)/g,(_,t,c)=>hold('<code>'+esc(c.length>2&&c[0]===' '&&c.at(-1)===' '?c.slice(1,-1):c)+'</code>'));
 s=s.replace(/\$\$([^$]+?)\$\$/g,(_,t)=>hold(tex(t,true)));
 s=s.replace(/\\\((.+?)\\\)/g,(_,t)=>hold(tex(t,false)));
 s=s.replace(/\\\[(.+?)\\\]/g,(_,t)=>hold(tex(t,true)));
 s=s.replace(/(^|[^\\$\w])\$(?![\s$])([^$\n]*?[^\s\\$])\$(?![\d$\w])/g,(_,p,t)=>p+hold(tex(t,false)));
 s=s.replace(/\\([\\`*_{}[\]()#+\-.!|~=$<>])/g,(_,c)=>hold(esc(c)));
 s=esc(s);
 s=s.replace(/&lt;(\/?)(kbd|sub|sup|mark|ins|br)\s*\/?&gt;/gi,'<$1$2>');
 s=s.replace(/!\[([^\]\n]*)\]\(([^)\s]+)[^)\n]*\)/g,(_,a,u)=>hold('<span class="img" title="'+u+'">'+icon('file')+(a||'Image')+'</span>'));
 s=s.replace(/\[([^\]\n]+)\]\(([^)\s]+)[^)\n]*\)/g,(_,t,u)=>hold('<a data-href="'+u+'" title="'+u+' · click to copy">'+t+'</a>'));
 s=s.replace(/(^|[\s(])(https?:\/\/[^\s<)\u0001]+[^\s<).,;:!?'\u0001])/g,(_,p,u)=>p+hold('<a data-href="'+u+'" title="Click to copy">'+u+'</a>'));
 s=s.replace(/\[\^([\w-]+)\]/g,'<sup class="fn">$1</sup>');
 s=s.replace(/(\*\*\*|___)(?=\S)([\s\S]*?\S)\1/g,'<strong><em>$2</em></strong>')
  .replace(/(\*\*|__)(?=\S)([\s\S]*?\S)\1/g,'<strong>$2</strong>')
  .replace(/(^|[^\w*])\*(?=[^\s*])([^*\n]*?[^\s*])\*(?![\w*])/g,'$1<em>$2</em>')
  .replace(/(^|[^\w])_(?=[^\s_])([^_\n]*?[^\s_])_(?!\w)/g,'$1<em>$2</em>')
  .replace(/~~(?=\S)([\s\S]*?\S)~~/g,'<del>$1</del>')
  .replace(/==(?=\S)([^=\n]*?\S)==/g,'<mark>$1</mark>');
 for(let n=0;n<3&&s.includes('\u0001');n++)s=s.replace(/\u0001(\d+)\u0002/g,(_,i)=>keep[i]);
 return s;
}
const LIST=/^(\s*)([-*+]|\d{1,9}[.)])(?:\s+(.*))?$/;
const FENCE=/^(\s*)(`{3,}|~{3,})\s*([^\s`]*)[^`]*$/;
const indentOf=l=>l.match(/^\s*/)[0].replace(/\t/g,'    ').length;
const isTableSep=l=>/^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(l||'')&&l.includes('-');
function startsBlock(lines,i){
 const l=lines[i];
 return FENCE.test(l)||/^\s{0,3}#{1,6}\s/.test(l)||/^\s{0,3}>/.test(l)||LIST.test(l)&&l.trim().length>1||/^\s*(\$\$|\\\[)\s*$/.test(l)||
  /^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(l)||(l.includes('|')&&isTableSep(lines[i+1]));
}
const cells=r=>{const t=r.trim().replace(/^\|/,'').replace(/(?<!\\)\|$/,'');return t.split(/(?<!\\)\|/).map(c=>c.trim().replace(/\\\|/g,'|'))};
const callouts={note:['Note','info'],tip:['Tip','bulb'],important:['Important','spark'],warning:['Warning','alert'],caution:['Caution','alert']};
function parse(lines){
 let out='',i=0;
 while(i<lines.length){
  const line=lines[i];let m;
  if(!line.trim()){i++;continue}
  if((m=line.match(FENCE))){
   const pad=m[1].length,mark=m[2],close=new RegExp('^\\s*'+(mark[0]==='`'?'`':'~')+'{'+mark.length+',}\\s*$');
   const body=[];i++;
   while(i<lines.length&&!close.test(lines[i])){body.push(lines[i].slice(Math.min(pad,indentOf(lines[i]))));i++}
   const closed=i<lines.length;i++;
   out+=codeBlock(body.join('\n'),m[3],closed);continue;
  }
  if((m=line.match(/^\s*(\$\$|\\\[)(.*)$/))){
   const end=m[1]==='$$'?'$$':'\\]';let rest=m[2];
   if(rest.trim().endsWith(end)&&rest.trim().length>end.length-1){out+='<div class="math">'+tex(rest.trim().slice(0,-end.length),true)+'</div>';i++;continue}
   const body=[rest];i++;
   while(i<lines.length&&!lines[i].includes(end)){body.push(lines[i]);i++}
   if(i<lines.length){body.push(lines[i].slice(0,lines[i].indexOf(end)));i++;out+='<div class="math">'+tex(body.join('\n'),true)+'</div>'}
   else out+='<div class="math pending-math">'+esc(body.join('\n'))+'</div>';
   continue;
  }
  if((m=line.match(/^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/))){const n=Math.min(6,m[1].length+2);out+='<h'+n+'>'+inline(m[2])+'</h'+n+'>';i++;continue}
  if(/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)){out+='<hr>';i++;continue}
  if(line.includes('|')&&isTableSep(lines[i+1])){
   const head=cells(line),align=cells(lines[i+1]).map(c=>c.startsWith(':')&&c.endsWith(':')?'center':c.endsWith(':')?'right':'');
   i+=2;const rows=[];
   while(i<lines.length&&lines[i].includes('|')&&lines[i].trim())rows.push(cells(lines[i++]));
   const td=(t,c,k)=>'<'+t+(align[k]?' style="text-align:'+align[k]+'"':'')+'>'+inline(c||'')+'</'+t+'>';
   out+='<div class="table"><table><thead><tr>'+head.map((c,k)=>td('th',c,k)).join('')+'</tr></thead><tbody>'+rows.map(r=>'<tr>'+head.map((_,k)=>td('td',r[k],k)).join('')+'</tr>').join('')+'</tbody></table></div>';
   continue;
  }
  if(/^\s{0,3}>/.test(line)){
   const body=[];
   while(i<lines.length&&lines[i].trim()&&(/^\s{0,3}>/.test(lines[i])||!startsBlock(lines,i)))body.push(lines[i++].replace(/^\s{0,3}>\s?/,''));
   const c=body[0]?.match(/^\[!(\w+)\]\s*(.*)$/);
   if(c&&callouts[c[1].toLowerCase()]){
    const [title,ic]=callouts[c[1].toLowerCase()];
    out+='<div class="callout '+c[1].toLowerCase()+'"><div class="callout-title">'+icon(ic)+(c[2]?inline(c[2]):title)+'</div>'+parse(body.slice(1))+'</div>';
   }else out+='<blockquote>'+parse(body)+'</blockquote>';
   continue;
  }
  if((m=line.match(LIST))&&line.trim().length>1){
   const base=indentOf(line),ordered=/\d/.test(m[2]),start=parseInt(m[2]);
   const items=[];let loose=false;
   while(i<lines.length){
    const l=lines[i],mm=l.match(LIST),ind=indentOf(l);
    if(mm&&ind<=base+1&&l.trim().length>1){
     if(/\d/.test(mm[2])!==ordered)break;
     items.push([mm[3]||'']);i++;continue;
    }
    if(!l.trim()){
     let j=i+1;while(j<lines.length&&!lines[j].trim())j++;
     const nm=j<lines.length&&lines[j].match(LIST);
     if(j<lines.length&&(indentOf(lines[j])>base+1||nm&&indentOf(lines[j])<=base+1&&/\d/.test(nm[2])===ordered)){
      if(!(indentOf(lines[j])>base+1))loose=true;
      items.at(-1).push('');i++;continue;
     }
     break;
    }
    if(ind>base){items.at(-1).push(l);i++;continue}
    if(items.at(-1).at(-1)!==''&&!startsBlock(lines,i)){items.at(-1).push(l.trim());i++;continue}
    break;
   }
   const li=item=>{
    const rest=item.slice(1),pad=Math.min(...rest.filter(x=>x.trim()).map(indentOf),99);
    let first=item[0],box='';
    const t=first.match(/^\[([ xX])\]\s+(.*)$/);
    if(t){box='<i class="task'+(t[1]===' '?'':' done')+'">'+(t[1]===' '?'':icon('check'))+'</i>';first=t[2]}
    const inner=[first,...rest.map(x=>x.slice(Math.min(pad,indentOf(x))))];
    let html=parse(inner);
    if(!loose)html=html.replace(/^<p>([\s\S]*?)<\/p>/,'$1');
    return '<li'+(box?' class="checkable"':'')+'>'+box+html+'</li>';
   };
   const tagName=ordered?'ol':'ul';
   out+='<'+tagName+(ordered&&start!==1?' start="'+start+'"':'')+'>'+items.map(li).join('')+'</'+tagName+'>';
   continue;
  }
  const para=[];
  while(i<lines.length&&lines[i].trim()&&(para.length===0||!startsBlock(lines,i)))para.push(lines[i++].trim());
  out+='<p>'+inline(para.join('\n')).replace(/\n/g,'<br>')+'</p>';
 }
 return out;
}
const mdCache=new Map();
function markdown(text){
 if(!text)return '';
 let html=mdCache.get(text);
 if(html===undefined){
  html=parse(text.replace(/\r\n?/g,'\n').split('\n'));
  mdCache.set(text,html);
  if(mdCache.size>300)mdCache.delete(mdCache.keys().next().value);
 }
 return html;
}
// Index where completed blocks end, so streaming only re-renders the last block.
function stableSplit(text){
 let pos=0,fence=null,math=false,split=0;
 const lines=text.split('\n');
 for(let k=0;k<lines.length-1;k++){
  const l=lines[k],m=l.match(FENCE);
  if(fence){if(new RegExp('^\\s*'+fence+'\\s*$').test(l))fence=null}
  else if(m)fence=m[2][0]==='`'?'`{'+m[2].length+',}':'~{'+m[2].length+',}';
  else if(/^\s*(\$\$|\\\[)\s*$/.test(l))math=!math;
  else if(!math&&!l.trim()&&lines[k+1]&&indentOf(lines[k+1])===0&&!LIST.test(lines[k+1])&&!/^\s*>/.test(lines[k+1]))split=pos+l.length+1;
  pos+=l.length+1;
 }
 return split;
}
function thinking(m,live){
 if(!m.thought)return '';
 const label=live&&!m.content?'<span class="shimmer">Thinking…</span>':'Thought'+(m.thinkTime?' for '+m.thinkTime+'s':'');
 return '<details class="think"'+(live&&!m.content?' open':'')+'><summary>'+icon('bulb')+label+'</summary><div>'+esc(m.thought)+'</div></details>';
}
function copyText(text){
 const area=document.createElement('textarea');area.value=text;area.style.position='fixed';area.style.left='-9999px';
 document.body.append(area);area.select();const ok=document.execCommand('copy');area.remove();return ok;
}
document.addEventListener('click',e=>{
 const t=e.target;
 const copy=t.closest('.copy-code');
 if(copy){
  const ok=copyText([...copy.closest('.code').querySelectorAll('.ln')].map(l=>l.textContent).join('\n').replace(/ $/gm,''));
  copy.classList.add('done');copy.innerHTML=icon(ok?'check':'x')+'<b>'+(ok?'Copied':'Failed')+'</b>';
  setTimeout(()=>{copy.classList.remove('done');copy.innerHTML=icon('copy')+'<b>Copy</b>'},1500);return;
 }
 const wrap=t.closest('.code-wrap');
 if(wrap){wrap.closest('.code').classList.toggle('wrap');return}
 const saveBtn=t.closest('.code-save');
 if(saveBtn){
  const block=saveBtn.closest('.code'),lang=block.dataset.lang;
  send('export',{name:'code',ext:langExt[lang]||'txt',text:[...block.querySelectorAll('.ln')].map(l=>l.textContent).join('\n')+'\n'});return;
 }
 const link=t.closest('a[data-href]');
 if(link){toast(copyText(link.dataset.href)?'Link copied. Mote stays offline, so open it in your browser.':link.dataset.href)}
});
