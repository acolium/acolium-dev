let p=Promise.resolve(0);for(let i=0;i<20000;i++)p=p.then(v=>v+1);globalThis.held=p;0
