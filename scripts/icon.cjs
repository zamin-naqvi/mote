// Draw Mote's three orbital rings with 4x supersampling for the Windows icon.
const fs = require('node:fs');
const n=128, rgba=Buffer.alloc(n*n*4), ico=Buffer.alloc(62+n*n*4+n*n/8);
ico.writeUInt16LE(1,2); ico.writeUInt16LE(1,4); ico[6]=ico[7]=n;
ico.writeUInt16LE(1,10); ico.writeUInt16LE(32,12);
ico.writeUInt32LE(ico.length-22,14); ico.writeUInt32LE(22,18);
ico.writeUInt32LE(40,22); ico.writeUInt32LE(n,26); ico.writeUInt32LE(2*n,30);
ico.writeUInt16LE(1,34); ico.writeUInt16LE(32,36);
for(let y=0;y<n;y++) for(let x=0;x<n;x++){
  let count=0, value=0;
  for(let a=0;a<4;a++) for(let b=0;b<4;b++){
    let u=(x+(a+.5)/4)/2-32,v=(y+(b+.5)/4)/2-32;
    if(Math.hypot(Math.max(0,Math.abs(u)-16),Math.max(0,Math.abs(v)-16))>16)continue;
    count++;
    let white=false;
    for(const [sx,sy,l] of [[12,39,10],[22,45,13],[35,45,13],[48,45,5]]){
      const dx=u+32-sx,dy=v+32-sy,t=Math.max(0,Math.min(l,(dx-2*dy)/5));
      if(Math.hypot(dx-t,dy+2*t)<2.9)white=true;
    }
    value+=white?255:17;
  }
  let pixel=Buffer.from([value/count,value/count,value/count,Math.round(count*255/16)]);
  pixel.copy(rgba,(y*n+x)*4);pixel.copy(ico,62+((n-y-1)*n+x)*4);
}
fs.writeFileSync(__dirname+'/../ui/mote.ico',ico);
fs.writeFileSync(__dirname+'/../ui/mote.rgba',rgba);
