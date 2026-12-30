(()=>{ const p={}; let n=0; for(let i=0;i<60000;i++){ const k='r'+i; p[k]=i; if(i>3){ const d='r'+(i-4); n+=p[d]; delete p[d]; } } return n; })()
