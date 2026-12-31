(()=>{ const s='hello world this is text'; let h=0; for(let i=0;i<20000;i++) for(let j=0;j<s.length;j++) h=(h*31+s.charCodeAt(j))|0; return h; })()
