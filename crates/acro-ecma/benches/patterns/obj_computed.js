(()=>{ let n=0; for(let i=0;i<60000;i++){const k=i&1?'a':'b'; const o={[k]:i,['z'+(i&3)]:1}; n+=o[k]} return n; })()
