// Minimal, safe Markdown: everything is escaped before formatting is applied.
const hashComment=/^(py|python|sh|bash|shell|zsh|rb|ruby|yaml|yml|toml|ps1|powershell|r|perl|make|makefile|dockerfile|ini|conf)$/;
const plainLangs=/^(|text|txt|plain|md|markdown|html|xml|svg|csv|log|output|console)$/;
const keywords=new Set(('abstract and as async await auto bool boolean break case catch char class const constexpr continue crate def default defer del delete do double elif else enum export extends extern false final finally float fn for foreach from func function go goto if impl implements import in include instanceof int interface is lambda let long loop match mod module mut namespace new nil none not null object of or override package pass private protected pub public raise readonly ref return self select short signed static struct super switch synchronized template this throw throws trait true try type typedef typeof union unsafe unsigned use using val var virtual void volatile where while with yield None True False string number any never unknown println print printf console std String Vec Option Result Some Ok Err').split(' '));
function highlight(code,lang){
 lang=(lang||'').toLowerCase();
 if(plainLangs.test(lang))return esc(code);
 const comment=hashComment.test(lang)?'#[^\\n]*':'\\/\\/[^\\n]*|\\/\\*[\\s\\S]*?(?:\\*\\/|$)';
 const re=new RegExp('('+comment+')|("(?:\\\\.|[^"\\\\\\n])*"?|\'(?:\\\\.|[^\'\\\\\\n])*\'?|`(?:\\\\.|[^`\\\\])*`?)|(\\b\\d[\\d_.]*(?:e[+-]?\\d+)?[a-z]*\\b|\\b0x[\\da-f]+\\b)|([A-Za-z_$][\\w$]*)(?=\\s*\\()|([A-Za-z_$][\\w$]*)','gi');
 let out='',last=0,m;
 while((m=re.exec(code))){
  out+=esc(code.slice(last,m.index));last=re.lastIndex;
  const t=esc(m[0]);
  if(m[1])out+='<i class="tc">'+t+'</i>';
  else if(m[2])out+='<i class="ts">'+t+'</i>';
  else if(m[3])out+='<i class="tn">'+t+'</i>';
  else if(m[4])out+=keywords.has(m[4])?'<i class="tk">'+t+'</i>':'<i class="tf">'+t+'</i>';
  else out+=keywords.has(m[5])?'<i class="tk">'+t+'</i>':t;
  if(m[0]==='')re.lastIndex++;
 }
 return out+esc(code.slice(last));
}
function inline(s){
 const codes=[];
 s=esc(s).replace(/\x60([^\x60\n]+)\x60/g,(_,c)=>'\u0000'+(codes.push(c)-1)+'\u0000');
 s=s.replace(/\*\*([^*\n]+)\*\*/g,'<strong>$1</strong>').replace(/__([^_\n]+)__/g,'<strong>$1</strong>')
  .replace(/(^|[\s(])\*([^*\n]+)\*(?=[\s).,!?:;]|$)/g,'$1<em>$2</em>').replace(/(^|[\s(])_([^_\n]+)_(?=[\s).,!?:;]|$)/g,'$1<em>$2</em>')
  .replace(/~~([^~\n]+)~~/g,'<del>$1</del>')
  .replace(/\[([^\]\n]+)\]\(([^)\s]+)\)/g,'<u title="$2">$1</u>');
 return s.replace(/\u0000(\d+)\u0000/g,(_,i)=>'<code>'+codes[i]+'</code>');
}
function table(rows){
 const cells=r=>r.trim().replace(/^\||\|$/g,'').split('|').map(c=>c.trim());
 const head=cells(rows[0]),body=rows.slice(2).map(cells);
 return '<div class="table"><table><thead><tr>'+head.map(c=>'<th>'+inline(c)+'</th>').join('')+'</tr></thead><tbody>'+
  body.map(r=>'<tr>'+head.map((_,i)=>'<td>'+inline(r[i]||'')+'</td>').join('')+'</tr>').join('')+'</tbody></table></div>';
}
function blocks(text){
 const lines=text.split('\n');let html='',para=[],list=null;
 const flush=()=>{if(para.length)html+='<p>'+para.map(inline).join('<br>')+'</p>';para=[]};
 const close=()=>{if(list){html+='</'+list+'>';list=null}};
 for(let i=0;i<lines.length;i++){
  const line=lines[i];let m;
  if(!line.trim()){flush();close();continue}
  if((m=line.match(/^(#{1,6})\s+(.*)$/))){flush();close();const n=Math.min(6,m[1].length+2);html+='<h'+n+'>'+inline(m[2])+'</h'+n+'>';continue}
  if(/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)){flush();close();html+='<hr>';continue}
  if(line.includes('|')&&/^\s*\|?\s*:?-{2,}/.test(lines[i+1]||'')){
   flush();close();const rows=[line,lines[i+1]];i+=2;
   while(i<lines.length&&lines[i].includes('|')&&lines[i].trim())rows.push(lines[i++]);
   i--;html+=table(rows);continue;
  }
  if((m=line.match(/^>\s?(.*)$/))){flush();close();html+='<blockquote>'+inline(m[1])+'</blockquote>';continue}
  if((m=line.match(/^\s*([-*+]|\d{1,3}[.)])\s+(.*)$/))){
   flush();const kind=/\d/.test(m[1])?'ol':'ul';
   if(list!==kind){close();html+='<'+kind+(kind==='ol'&&parseInt(m[1])>1?' start="'+parseInt(m[1])+'"':'')+'>';list=kind}
   const task=m[2].match(/^\[([ xX])\]\s+(.*)$/);
   html+='<li>'+(task?(task[1]===' '?'☐ ':'☑ ')+inline(task[2]):inline(m[2]))+'</li>';continue;
  }
  if(list&&/^\s{2,}\S/.test(line)){html=html.replace(/<\/li>$/,'<br>'+inline(line.trim())+'</li>');continue}
  close();para.push(line);
 }
 flush();close();return html;
}
function markdown(text){
 const parts=text.split(/^[ \t]*\x60{3,}/m);
 return parts.map((part,i)=>{
  if(i%2===0)return blocks(part);
  const nl=part.indexOf('\n'),lang=(nl<0?part:part.slice(0,nl)).trim().split(/\s/)[0];
  const code=nl<0?'':part.slice(nl+1).replace(/\n$/,'');
  return '<div class="code"><div class="code-head"><span>'+esc(lang||'code')+'</span><button class="copy-code" title="Copy code">'+icon('copy')+'Copy</button></div><pre>'+highlight(code,lang)+'</pre></div>';
 }).join('');
}
function thinking(m,live){
 if(!m.thought)return '';
 const label=live&&!m.content?'<span class="shimmer">Thinking…</span>':'Thought'+(m.thinkTime?' for '+m.thinkTime+'s':'');
 return '<details class="think"'+(live&&!m.content?' open':'')+'><summary>'+icon('bulb')+label+'</summary><div>'+esc(m.thought)+'</div></details>';
}
document.addEventListener('click',e=>{
 const b=e.target.closest('.copy-code');if(!b)return;
 const area=document.createElement('textarea');area.value=b.closest('.code').querySelector('pre').textContent;
 area.style.position='fixed';area.style.left='-9999px';document.body.append(area);area.select();
 const ok=document.execCommand('copy');area.remove();
 b.innerHTML=icon(ok?'check':'x')+(ok?'Copied':'Failed');setTimeout(()=>b.innerHTML=icon('copy')+'Copy',1600);
});
