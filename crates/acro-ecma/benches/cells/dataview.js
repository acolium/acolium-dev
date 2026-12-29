function run(){const v=new DataView(new ArrayBuffer(1024));let s=0;for(let i=0;i<60000;i++){v.setUint32((i*4)&1020,i,true);s+=v.getUint16((i*2)&1022);}return s;}run()
