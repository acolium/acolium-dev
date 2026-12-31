(()=>{ const s='The quick brown fox'; let n=0; for(let i=0;i<120000;i++) n+=s.slice(4,9).length+s.substring(2,5).length+s.at(-1).length; return n; })()
