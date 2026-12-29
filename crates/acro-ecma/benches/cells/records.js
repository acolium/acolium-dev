function run(){const a=[];for(let i=0;i<50000;i++)a.push({id:i,name:'n'+i,tags:[i],on:(i&1)===0});let s=0;for(const r of a)if(r.on)s+=r.name.length+r.tags[0];globalThis.held=a;return s;}run()
