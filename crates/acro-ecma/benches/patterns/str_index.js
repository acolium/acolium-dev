(()=>{ const s='the quick brown fox jumps over the lazy dog'; let n=0; for(let i=0;i<150000;i++) n+=s.indexOf('lazy')+(s.includes('cat')?1:0)+(s.startsWith('the')?1:0); return n; })()
