(()=>{ let n=0; for(let i=0;i<100000;i++){ n+=`id-${i}-${i&7}:x`.length } return n; })()
