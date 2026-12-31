function run(){const a=new Float64Array(2000);for(let k=0;k<60;k++)for(let i=0;i<a.length;i++)a[i]=a[i]*0.5+i;let s=0;for(const v of a)s+=v;return Math.round(s);}run()
