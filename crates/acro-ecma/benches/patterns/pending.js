(()=>{ const p={}; let n=0; const ks=['a','b','c','d','e']; for(let i=0;i<100000;i++){ p[ks[i%5]]=i; delete p[ks[(i*3)%5]]; if(ks[i%4] in p) n++; } return n; })()
