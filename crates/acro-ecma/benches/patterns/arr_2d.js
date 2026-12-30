(()=>{ const g=Array.from({length:50},()=>new Array(50).fill(1)); let n=0; for(let k=0;k<60;k++) for(let y=0;y<50;y++) for(let x=0;x<50;x++) n+=g[y][x]; return n; })()
