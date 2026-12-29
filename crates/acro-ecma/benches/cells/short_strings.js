function run(){const a=[];for(let i=0;i<100000;i++)a.push('item-'+i);let s=0;for(const t of a)s+=t.length;globalThis.held=a;return s;}run()
