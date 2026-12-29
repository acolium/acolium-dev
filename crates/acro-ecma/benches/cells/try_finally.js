function run(){let s=0;for(let i=0;i<150000;i++){try{if(i%3===0)continue;s+=i&7;}finally{s+=1;}}return s;}run()
