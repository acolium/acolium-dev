(()=>{ const a=Object.create({x:1,y:2}); a.z=1; let n=0; for(let i=0;i<300000;i++){ if('z' in a) n++; if('x' in a) n++; if('toString' in a) n++; } return n; })()
