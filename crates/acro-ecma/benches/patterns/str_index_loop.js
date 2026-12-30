(()=>{ const s='hello world this is text'; let n=0; for(let i=0;i<20000;i++) for(let j=0;j<s.length;j++) if(s[j]==='s') n++; return n; })()
