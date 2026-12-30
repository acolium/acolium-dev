(()=>{ let n=0; for(let i=0;i<20000;i++) for(const c of 'hello wörld ✓ text') n+=c.length; return n; })()
