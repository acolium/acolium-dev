function run(){let t='';for(let i=0;i<20000;i++)t+=String.fromCharCode(0x4e00+i%500);let s=0;for(const c of t)s+=c.codePointAt(0);return s;}run()
