(()=>{ let n=0; for(let i=0;i<300;i++){let s=''; for(let j=0;j<300;j++) s+=String.fromCharCode(97+j%26); n+=s.length+s.charCodeAt(150)} return n; })()
