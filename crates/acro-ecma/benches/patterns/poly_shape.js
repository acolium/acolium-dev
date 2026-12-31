(()=>{ const o=[{x:1},{y:1,x:2},{z:1,x:3},{w:1,x:4},{q:1,x:5},{r:1,x:6}]; let n=0; for(let i=0;i<300000;i++) n+=o[i%6].x; return n; })()
